// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox_directory_database_unittest.cc`. The C++ tests use a real
//! LevelDB database and corrupt its files. Here the database is the in-memory
//! [`FakeEnv`]: a corrupt or missing manifest is a state of the fake, and the
//! fake's repair removes that state when the C++ repair would succeed. The data
//! files of the tests are real files in a temporary directory.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use storage_browser_s1::file_path::FilePath;
use storage_browser_s1::file_system_util::file_path_to_string;

use super::{FileId, FileInfo, SandboxDirectoryDatabase};
use crate::leveldb::{BatchOp, Db, Env, IoMethod, Options, Status, WriteBatch};

/// How the fake database is damaged. The C++ tests damage the files of LevelDB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Damage {
    /// The manifest is damaged, and `RepairDB` can rebuild the database.
    Repairable,
    /// The manifest and the log are damaged, and `RepairDB` fails.
    Unrepairable,
    /// The manifest is missing, which is an I/O error, not a corruption.
    MissingManifest,
}

#[derive(Default)]
struct FakeDb {
    entries: BTreeMap<Vec<u8>, Vec<u8>>,
    damage: Option<Damage>,
}

/// An open database of the fake environment.
struct FakeHandle(Rc<RefCell<FakeDb>>);

impl Db for FakeHandle {
    fn get(&self, key: &[u8]) -> Result<Vec<u8>, Status> {
        self.0
            .borrow()
            .entries
            .get(key)
            .cloned()
            .ok_or(Status::NotFound)
    }

    fn put(&mut self, key: &[u8], value: &[u8]) -> Status {
        self.0
            .borrow_mut()
            .entries
            .insert(key.to_vec(), value.to_vec());
        Status::Ok
    }

    fn delete(&mut self, key: &[u8]) -> Status {
        self.0.borrow_mut().entries.remove(key);
        Status::Ok
    }

    fn write(&mut self, batch: &WriteBatch) -> Status {
        let mut db = self.0.borrow_mut();
        for op in batch.ops() {
            match op {
                BatchOp::Put(key, value) => {
                    db.entries.insert(key.clone(), value.clone());
                }
                BatchOp::Delete(key) => {
                    db.entries.remove(key);
                }
            }
        }
        Status::Ok
    }

    fn entries_from(&self, start: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
        self.0
            .borrow()
            .entries
            .range(start.to_vec()..)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }
}

/// An in-memory environment. The databases live as long as the environment,
/// as files on disk would.
#[derive(Default)]
struct FakeEnv {
    dbs: RefCell<BTreeMap<Vec<u8>, Rc<RefCell<FakeDb>>>>,
    /// As `TooManyOpenFilesEnv`: while set, opening fails with a transient I/O
    /// error.
    fail_opens: Cell<bool>,
}

impl FakeEnv {
    fn set_fail_opens(&self, fail_opens: bool) {
        self.fail_opens.set(fail_opens);
    }

    /// Damages the database at `db_path`, if it exists.
    fn damage(&self, db_path: &[u8], damage: Damage) {
        let db = self.dbs.borrow().get(db_path).cloned();
        if let Some(db) = db {
            db.borrow_mut().damage = Some(damage);
        }
    }
}

impl Env for FakeEnv {
    fn open(&self, path: &[u8], options: &Options) -> Result<Box<dyn Db>, Status> {
        if self.fail_opens.get() {
            return Err(Status::IoError {
                method: IoMethod::LockFile,
                error: FileError::TOO_MANY_OPENED,
            });
        }
        let existing = self.dbs.borrow().get(path).cloned();
        let db = match existing {
            Some(db) => db,
            None => {
                if !options.create_if_missing {
                    return Err(Status::Unknown);
                }
                let db = Rc::new(RefCell::new(FakeDb::default()));
                self.dbs.borrow_mut().insert(path.to_vec(), db.clone());
                db
            }
        };
        let damage = db.borrow().damage;
        match damage {
            None => Ok(Box::new(FakeHandle(db))),
            Some(Damage::MissingManifest) => Err(Status::IoError {
                method: IoMethod::NewSequentialFile,
                error: FileError::NOT_FOUND,
            }),
            Some(Damage::Repairable | Damage::Unrepairable) => Err(Status::Corruption),
        }
    }

    fn destroy(&self, path: &[u8], _options: &Options) -> Status {
        let removed = self.dbs.borrow_mut().remove(path);
        drop(removed);
        Status::Ok
    }

    fn repair(&self, path: &[u8], _options: &Options) -> Status {
        let db = self.dbs.borrow().get(path).cloned();
        let Some(db) = db else {
            return Status::Unknown;
        };
        let damage = db.borrow().damage;
        match damage {
            None => Status::Ok,
            Some(Damage::Unrepairable) => Status::Corruption,
            Some(Damage::Repairable | Damage::MissingManifest) => {
                db.borrow_mut().damage = None;
                Status::Ok
            }
        }
    }

    fn delete_db(&self, directory: &FilePath, _options: &Options) -> Status {
        // The fake removes every database under `directory`.
        let directory = directory.value();
        self.dbs
            .borrow_mut()
            .retain(|key, _| !key.starts_with(directory));
        Status::Ok
    }
}

/// A temporary directory, removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "storage-browser-s2-sandbox-db-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let dir = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temporary directory");
        Self(dir)
    }

    fn path(&self) -> FilePath {
        FilePath::from_bytes(self.0.as_os_str().as_bytes().to_vec())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn os(path: &FilePath) -> PathBuf {
    PathBuf::from(OsString::from_vec(path.value().to_vec()))
}

fn fp(text: &str) -> FilePath {
    FilePath::from_utf8_unsafe(text)
}

/// Seconds since the Unix epoch, as `InSecondsFSinceUnixEpoch`.
fn secs(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_secs_f64()
}

/// A time with a fraction of a second, so that the rounding is visible.
fn some_time() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs(1_700_000_000) + TimeDelta::from_micros(500_000)
}

/// The fixture of `SandboxDirectoryDatabaseTest`.
struct Fixture {
    base: TempDir,
    env: Rc<FakeEnv>,
    db: Option<SandboxDirectoryDatabase>,
}

impl Fixture {
    fn new() -> Self {
        let mut fixture = Self {
            base: TempDir::new(),
            env: Rc::new(FakeEnv::default()),
            db: None,
        };
        fixture.init_database();
        fixture
    }

    fn init_database(&mut self) {
        self.close_database();
        self.db = Some(SandboxDirectoryDatabase::new(
            self.path(),
            self.env.clone(),
            Histograms::default(),
        ));
    }

    fn close_database(&mut self) {
        self.db = None;
    }

    fn db(&mut self) -> &mut SandboxDirectoryDatabase {
        self.db.as_mut().expect("the database is open")
    }

    fn path(&self) -> FilePath {
        self.base.path()
    }

    /// `path().Append(kDirectoryDatabaseName)`, as the bytes that the database
    /// is opened with.
    fn db_path(&self) -> Vec<u8> {
        file_path_to_string(&self.path().append(b"Paths"))
    }

    fn add_file_info(&mut self, parent_id: FileId, name: &str) -> Result<FileId, FileError> {
        let info = FileInfo {
            parent_id,
            name: name.as_bytes().to_vec(),
            ..FileInfo::default()
        };
        self.db().add_file_info(&info)
    }

    fn create_directory(&mut self, parent_id: FileId, name: &str) -> FileId {
        let info = FileInfo {
            parent_id,
            name: name.as_bytes().to_vec(),
            ..FileInfo::default()
        };
        self.db().add_file_info(&info).expect("add directory")
    }

    /// Adds a file entry, and creates its backing file in the data directory.
    fn create_file(&mut self, parent_id: FileId, name: &str, data_path: &str) -> FileId {
        let info = FileInfo {
            parent_id,
            name: name.as_bytes().to_vec(),
            data_path: fp(data_path).normalize_path_separators(),
            ..FileInfo::default()
        };
        let file_id = self.db().add_file_info(&info).expect("add file");

        let local_path = self.path().append(data_path.as_bytes());
        let local_dir = os(&local_path.dir_name());
        if !local_dir.is_dir() {
            fs::create_dir_all(&local_dir).expect("create directory");
        }
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(os(&local_path))
            .expect("create backing file");
        file_id
    }

    /// Makes a link from `parent_id` to `child_id` with `name`.
    fn make_hierarchy_link(&mut self, parent_id: FileId, child_id: FileId, name: &[u8]) {
        let mut key = b"CHILD_OF:".to_vec();
        key.extend_from_slice(parent_id.to_string().as_bytes());
        key.push(b':');
        key.extend_from_slice(name);
        let value = child_id.to_string().into_bytes();
        let status = self
            .db()
            .db
            .as_mut()
            .expect("database is open")
            .put(&key, &value);
        assert!(status.is_ok());
    }

    /// Deletes the link from the parent of `file_id` to `file_id`.
    fn delete_hierarchy_link(&mut self, file_id: FileId) {
        let info = self.db().get_file_info(file_id).expect("file info");
        let mut key = b"CHILD_OF:".to_vec();
        key.extend_from_slice(info.parent_id.to_string().as_bytes());
        key.push(b':');
        key.extend_from_slice(&info.name);
        let status = self
            .db()
            .db
            .as_mut()
            .expect("database is open")
            .delete(&key);
        assert!(status.is_ok());
    }

    /// Moves the database entry of `file_id` to `new_key`.
    fn replace_file_entry_key(&mut self, file_id: FileId, new_key: &[u8]) {
        let old_key = file_id.to_string().into_bytes();
        let db = self.db().db.as_mut().expect("database is open");
        let value = db.get(&old_key).expect("entry exists");
        assert!(db.put(new_key, &value).is_ok());
        assert!(db.delete(&old_key).is_ok());
    }
}

#[test]
fn test_missing_file_get_info() {
    // TestMissingFileGetInfo
    let mut f = Fixture::new();
    assert!(f.db().get_file_info(888).is_none());
}

#[test]
fn test_get_root_file_info_before_create() {
    // TestGetRootFileInfoBeforeCreate
    let mut f = Fixture::new();
    let info = f.db().get_file_info(0).expect("root info");
    assert_eq!(info.parent_id, 0);
    assert!(info.name.is_empty());
    assert!(info.data_path.is_empty());
}

#[test]
fn test_missing_parent_add_file_info() {
    // TestMissingParentAddFileInfo
    let mut f = Fixture::new();
    assert_eq!(f.add_file_info(7, "foo"), Err(FileError::NOT_A_DIRECTORY));
}

#[test]
fn test_add_name_clash() {
    // TestAddNameClash
    let mut f = Fixture::new();
    let file_id = f.create_directory(0, "dir 0");

    // Check for name clash in the root directory.
    assert_eq!(f.add_file_info(0, "dir 0"), Err(FileError::EXISTS));
    assert_eq!(f.add_file_info(0, "dir 1"), Ok(file_id + 1));

    assert_eq!(f.add_file_info(file_id, "subdir 0"), Ok(file_id + 2));

    // Check for name clash in a subdirectory.
    assert_eq!(f.add_file_info(file_id, "subdir 0"), Err(FileError::EXISTS));
    assert!(f.add_file_info(file_id, "subdir 1").is_ok());
}

#[test]
fn test_rename_no_move_name_clash() {
    // TestRenameNoMoveNameClash
    let mut f = Fixture::new();
    let file_id0 = f.create_directory(0, "foo");
    assert!(f.add_file_info(0, "bar").is_ok());

    let mut info = FileInfo {
        parent_id: 0,
        name: b"bar".to_vec(),
        ..FileInfo::default()
    };
    assert!(!f.db().update_file_info(file_id0, &info));
    info.name = b"bas".to_vec();
    assert!(f.db().update_file_info(file_id0, &info));
}

#[test]
fn test_move_same_name_name_clash() {
    // TestMoveSameNameNameClash
    let mut f = Fixture::new();
    let file_id0 = f.create_directory(0, "foo");
    let file_id1 = f.create_directory(file_id0, "foo");

    let mut info = FileInfo {
        parent_id: 0,
        name: b"foo".to_vec(),
        ..FileInfo::default()
    };
    assert!(!f.db().update_file_info(file_id1, &info));
    info.name = b"bar".to_vec();
    assert!(f.db().update_file_info(file_id1, &info));
}

#[test]
fn test_move_rename_name_clash() {
    // TestMoveRenameNameClash
    let mut f = Fixture::new();
    let file_id0 = f.create_directory(0, "foo");
    let file_id1 = f.create_directory(file_id0, "bar");

    let mut info = FileInfo {
        parent_id: 0,
        name: b"foo".to_vec(),
        ..FileInfo::default()
    };
    assert!(!f.db().update_file_info(file_id1, &info));
    info.name = b"bar".to_vec();
    assert!(f.db().update_file_info(file_id1, &info));
    // Also test a successful move+rename.
    info.parent_id = file_id0;
    info.name = b"bas".to_vec();
    assert!(f.db().update_file_info(file_id1, &info));
}

#[test]
fn test_remove_with_children() {
    // TestRemoveWithChildren
    let mut f = Fixture::new();
    let file_id0 = f.create_directory(0, "foo");
    let file_id1 = f.create_directory(file_id0, "foo");
    assert!(!f.db().remove_file_info(file_id0));
    assert!(f.db().remove_file_info(file_id1));
    assert!(f.db().remove_file_info(file_id0));
}

#[test]
fn test_get_child_with_name() {
    // TestGetChildWithName
    let mut f = Fixture::new();
    let file_id0 = f.create_directory(0, "foo");
    let file_id1 = f.create_directory(file_id0, "bar");
    assert_ne!(file_id0, file_id1);

    assert_eq!(f.db().get_child_with_name(0, b"bar"), None);
    assert_eq!(f.db().get_child_with_name(0, b"foo"), Some(file_id0));
    assert_eq!(f.db().get_child_with_name(file_id0, b"foo"), None);
    assert_eq!(f.db().get_child_with_name(file_id0, b"bar"), Some(file_id1));
}

#[test]
fn test_get_file_with_path() {
    // TestGetFileWithPath
    let mut f = Fixture::new();
    let file_id0 = f.create_directory(0, "foo");
    let file_id1 = f.create_directory(file_id0, "bar");
    let file_id2 = f.create_directory(file_id1, "dog");
    assert_ne!(file_id0, file_id1);
    assert_ne!(file_id0, file_id2);
    assert_ne!(file_id1, file_id2);

    let mut path = fp("foo");
    assert_eq!(f.db().get_file_with_path(&path), Some(file_id0));

    path = path.append(b"bar");
    assert_eq!(f.db().get_file_with_path(&path), Some(file_id1));

    path = path.append(b"dog");
    assert_eq!(f.db().get_file_with_path(&path), Some(file_id2));
}

#[test]
fn test_list_children() {
    // TestListChildren
    let mut f = Fixture::new();
    // No children in the root.
    assert_eq!(f.db().list_children(0), Some(Vec::new()));

    // One child in the root.
    let file_id0 = f.create_directory(0, "foo");
    assert_eq!(f.db().list_children(0), Some(vec![file_id0]));

    // Two children in the root.
    let file_id1 = f.create_directory(0, "bar");
    let children = f.db().list_children(0).expect("children");
    assert_eq!(children.len(), 2);
    if children[0] == file_id0 {
        assert_eq!(children[1], file_id1);
    } else {
        assert_eq!(children[1], file_id0);
        assert_eq!(children[0], file_id1);
    }

    // No children in a subdirectory.
    assert_eq!(f.db().list_children(file_id0), Some(Vec::new()));

    // One child in a subdirectory.
    let file_id2 = f.create_directory(file_id0, "foo");
    assert_eq!(f.db().list_children(file_id0), Some(vec![file_id2]));

    // Two children in a subdirectory.
    let file_id3 = f.create_directory(file_id0, "bar");
    let children = f.db().list_children(file_id0).expect("children");
    assert_eq!(children.len(), 2);
    if children[0] == file_id2 {
        assert_eq!(children[1], file_id3);
    } else {
        assert_eq!(children[1], file_id2);
        assert_eq!(children[0], file_id3);
    }
}

#[test]
fn test_update_modification_time() {
    // TestUpdateModificationTime
    let mut f = Fixture::new();
    let info0 = FileInfo {
        parent_id: 0,
        name: b"name".to_vec(),
        data_path: fp("fake path"),
        modification_time: some_time(),
    };
    let file_id = f.db().add_file_info(&info0).expect("add");
    let mut info1 = f.db().get_file_info(file_id).expect("info");
    assert_eq!(info0.name, info1.name);
    assert_eq!(info0.parent_id, info1.parent_id);
    assert_eq!(info0.data_path, info1.data_path);
    assert_eq!(
        secs(info0.modification_time).floor(),
        secs(info1.modification_time)
    );

    assert!(f.db().update_modification_time(file_id, Time::UNIX_EPOCH));
    info1 = f.db().get_file_info(file_id).expect("info");
    assert_eq!(info0.name, info1.name);
    assert_eq!(info0.parent_id, info1.parent_id);
    assert_eq!(info0.data_path, info1.data_path);
    assert_ne!(info0.modification_time, info1.modification_time);
    assert_eq!(
        secs(info1.modification_time),
        secs(Time::UNIX_EPOCH).floor()
    );

    assert!(!f.db().update_modification_time(999, Time::UNIX_EPOCH));
}

#[test]
fn test_simple_file_operations() {
    // TestSimpleFileOperations
    let mut f = Fixture::new();
    assert!(f.db().get_file_info(888).is_none());
    let info0 = FileInfo {
        parent_id: 0,
        data_path: fp("foo"),
        name: b"file name".to_vec(),
        modification_time: some_time(),
    };
    let file_id = f.db().add_file_info(&info0).expect("add");
    let info1 = f.db().get_file_info(file_id).expect("info");
    assert_eq!(info0.parent_id, info1.parent_id);
    assert_eq!(info0.data_path, info1.data_path);
    assert_eq!(info0.name, info1.name);
    assert_eq!(
        secs(info0.modification_time).floor(),
        secs(info1.modification_time)
    );
}

#[test]
fn test_overwriting_move_file_src_directory() {
    // TestOverwritingMoveFileSrcDirectory
    let mut f = Fixture::new();
    let directory_id = f.create_directory(0, "directory");
    let info1 = FileInfo {
        parent_id: 0,
        data_path: fp("bar"),
        name: b"file".to_vec(),
        modification_time: Time::UNIX_EPOCH,
    };
    let file_id = f.db().add_file_info(&info1).expect("add");
    assert!(!f.db().overwriting_move_file(directory_id, file_id));
}

#[test]
fn test_overwriting_move_file_dest_directory() {
    // TestOverwritingMoveFileDestDirectory
    let mut f = Fixture::new();
    let info0 = FileInfo {
        parent_id: 0,
        name: b"file".to_vec(),
        data_path: fp("bar"),
        modification_time: some_time(),
    };
    let file_id = f.db().add_file_info(&info0).expect("add");
    let directory_id = f.create_directory(0, "directory");
    assert!(!f.db().overwriting_move_file(file_id, directory_id));
}

#[test]
fn test_overwriting_move_file_success() {
    // TestOverwritingMoveFileSuccess
    let mut f = Fixture::new();
    let info0 = FileInfo {
        parent_id: 0,
        data_path: fp("foo"),
        name: b"file name 0".to_vec(),
        modification_time: some_time(),
    };
    let file_id0 = f.db().add_file_info(&info0).expect("add");

    let dir_id = f.create_directory(0, "directory name");

    let info1 = FileInfo {
        parent_id: dir_id,
        data_path: fp("bar"),
        name: b"file name 1".to_vec(),
        modification_time: Time::UNIX_EPOCH,
    };
    let file_id1 = f.db().add_file_info(&info1).expect("add");

    assert!(f.db().overwriting_move_file(file_id0, file_id1));

    assert_eq!(f.db().get_file_with_path(&fp("file name 0")), None);
    let check_id = f
        .db()
        .get_file_with_path(&fp("directory name").append(b"file name 1"))
        .expect("moved file");
    let check_info = f.db().get_file_info(check_id).expect("info");
    assert_eq!(info0.data_path, check_info.data_path);
}

#[test]
fn test_get_next_integer() {
    // TestGetNextInteger
    let mut f = Fixture::new();
    assert_eq!(f.db().get_next_integer(), Some(0));
    assert_eq!(f.db().get_next_integer(), Some(1));
    f.init_database();
    assert_eq!(f.db().get_next_integer(), Some(2));
    assert_eq!(f.db().get_next_integer(), Some(3));
    f.init_database();
    assert_eq!(f.db().get_next_integer(), Some(4));
}

#[test]
fn test_consistency_check_empty() {
    // TestConsistencyCheck_Empty
    let mut f = Fixture::new();
    assert!(f.db().is_file_system_consistent());
    assert_eq!(f.db().get_next_integer(), Some(0));
    assert!(f.db().is_file_system_consistent());
}

#[test]
fn test_consistency_check_consistent() {
    // TestConsistencyCheck_Consistent
    let mut f = Fixture::new();
    f.create_file(0, "foo", "hoge");
    let dir_id = f.create_directory(0, "bar");
    f.create_file(dir_id, "baz", "fuga");
    f.create_file(dir_id, "fizz", "buzz");

    assert!(f.db().is_file_system_consistent());
}

#[test]
fn test_consistency_check_backing_multi_entry() {
    // TestConsistencyCheck_BackingMultiEntry
    let mut f = Fixture::new();
    let backing_file_name = "the celeb";
    f.create_file(0, "foo", backing_file_name);

    assert!(f.db().is_file_system_consistent());
    fs::remove_file(os(&f.path().append(backing_file_name.as_bytes()))).expect("delete");
    f.create_file(0, "bar", backing_file_name);
    assert!(!f.db().is_file_system_consistent());
}

#[test]
fn test_consistency_check_file_lost() {
    // TestConsistencyCheck_FileLost
    let mut f = Fixture::new();
    let backing_file_name = "hoge";
    f.create_file(0, "foo", backing_file_name);

    assert!(f.db().is_file_system_consistent());
    fs::remove_file(os(&f.path().append(backing_file_name.as_bytes()))).expect("delete");
    assert!(f.db().is_file_system_consistent());
}

#[test]
fn test_consistency_check_file_lost_remove_failure() {
    // TestConsistencyCheck_FileLostRemoveFailure
    let mut f = Fixture::new();
    let backing_file_name = "hoge";
    let file_id = f.create_file(0, "foo", backing_file_name);

    assert!(f.db().is_file_system_consistent());
    fs::remove_file(os(&f.path().append(backing_file_name.as_bytes()))).expect("delete");

    // Replace the canonical key with a non-canonical one so that ScanDatabase()
    // visits the entry and attempts RemoveFileInfo(), which fails and closes the
    // database via HandleError().
    f.replace_file_entry_key(file_id, format!("0{file_id}").as_bytes());

    assert!(!f.db().is_file_system_consistent());
}

#[test]
fn test_consistency_check_orphan_file() {
    // TestConsistencyCheck_OrphanFile
    let mut f = Fixture::new();
    f.create_file(0, "foo", "hoge");

    assert!(f.db().is_file_system_consistent());

    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(os(&f.path().append(b"Orphan File")))
        .expect("create orphan");

    assert!(f.db().is_file_system_consistent());
}

// Not in the C++ file. `base::GetFileInfo` and `base::FileEnumerator` use stat,
// which follows a symbolic link, so these two tests follow the C++ for links.

#[test]
fn test_consistency_check_keeps_backing_file_that_is_symbolic_link() {
    // A backing file that is a link to a regular file is a normal file.
    let mut f = Fixture::new();
    let link_id = f.create_file(0, "foo", "link");
    f.create_file(0, "bar", "target");
    fs::remove_file(os(&f.path().append(b"link"))).expect("delete");
    std::os::unix::fs::symlink("target", os(&f.path().append(b"link"))).expect("symlink");

    assert!(f.db().is_file_system_consistent());
    assert_eq!(f.db().get_child_with_name(0, b"foo"), Some(link_id));
}

#[test]
fn test_consistency_check_leaves_dangling_symbolic_link_without_entry() {
    // The stat of a dangling link fails, so the scan skips it and does not delete it.
    let mut f = Fixture::new();
    f.create_file(0, "foo", "hoge");
    std::os::unix::fs::symlink("missing", os(&f.path().append(b"dangling"))).expect("symlink");

    assert!(f.db().is_file_system_consistent());
    assert!(os(&f.path().append(b"dangling")).symlink_metadata().is_ok());
}

#[test]
fn test_consistency_check_root_loop() {
    // TestConsistencyCheck_RootLoop
    let mut f = Fixture::new();
    assert!(f.db().is_file_system_consistent());
    f.make_hierarchy_link(0, 0, b"");
    assert!(!f.db().is_file_system_consistent());
}

#[test]
fn test_consistency_check_directory_loop() {
    // TestConsistencyCheck_DirectoryLoop
    let mut f = Fixture::new();
    let dir1_id = f.create_directory(0, "foo");
    let dir2_id = f.create_directory(dir1_id, "bar");

    assert!(f.db().is_file_system_consistent());
    f.make_hierarchy_link(dir2_id, dir1_id, b"foo");
    assert!(!f.db().is_file_system_consistent());
}

#[test]
fn test_consistency_check_name_mismatch() {
    // TestConsistencyCheck_NameMismatch
    let mut f = Fixture::new();
    let dir_id = f.create_directory(0, "foo");
    let file_id = f.create_file(dir_id, "bar", "hoge/fuga/piyo");

    assert!(f.db().is_file_system_consistent());
    f.delete_hierarchy_link(file_id);
    f.make_hierarchy_link(dir_id, file_id, b"baz");
    assert!(!f.db().is_file_system_consistent());
}

#[test]
fn test_consistency_check_wrecked_entries() {
    // TestConsistencyCheck_WreckedEntries
    let mut f = Fixture::new();
    let dir1_id = f.create_directory(0, "foo");
    let dir2_id = f.create_directory(dir1_id, "bar");
    f.create_file(dir2_id, "baz", "fizz/buzz");

    assert!(f.db().is_file_system_consistent());
    // Delete link from |dir1_id| to |dir2_id|.
    f.delete_hierarchy_link(dir2_id);
    assert!(!f.db().is_file_system_consistent());
}

#[test]
fn test_repair_database_success() {
    // TestRepairDatabase_Success
    let mut f = Fixture::new();
    f.create_file(0, "foo", "hoge");
    let file_id_prev = f.create_file(0, "bar", "fuga");

    let db_path = f.db_path();
    f.close_database();
    // The manifest is zeroed, and the repair rebuilds the database.
    f.env.damage(&db_path, Damage::Repairable);
    f.init_database();
    assert!(!f.db().is_file_system_consistent());

    assert_eq!(f.db().get_child_with_name(0, b"bar"), Some(file_id_prev));

    assert!(f.db().is_file_system_consistent());
}

#[test]
fn test_repair_database_failure() {
    // TestRepairDatabase_Failure
    let mut f = Fixture::new();
    f.create_file(0, "foo", "hoge");
    f.create_file(0, "bar", "fuga");

    let db_path = f.db_path();
    f.close_database();
    // The manifest and the log are both damaged, and the repair fails.
    f.env.damage(&db_path, Damage::Unrepairable);
    f.init_database();
    assert!(!f.db().is_file_system_consistent());

    assert_eq!(f.db().get_child_with_name(0, b"bar"), None);
    assert!(f.db().is_file_system_consistent());
}

#[test]
fn test_repair_database_missing_manifest() {
    // TestRepairDatabase_MissingManifest
    let mut f = Fixture::new();
    f.create_file(0, "foo", "hoge");
    let file_id_prev = f.create_file(0, "bar", "fuga");

    let db_path = f.db_path();
    f.close_database();
    f.env.damage(&db_path, Damage::MissingManifest);

    f.init_database();
    assert!(!f.db().is_file_system_consistent());

    assert_eq!(f.db().get_child_with_name(0, b"bar"), Some(file_id_prev));

    assert!(f.db().is_file_system_consistent());
}

#[test]
fn no_recovery_for_transient_error_test() {
    // NoRecoveryForTransientErrorTest
    let mut f = Fixture::new();
    let file_id = f.create_file(0, "foo", "hoge");
    f.close_database();

    let env = f.env.clone();
    let mut database = SandboxDirectoryDatabase::new(f.path(), env.clone(), Histograms::default());

    // A transient error must not make the database get repaired or deleted.
    env.set_fail_opens(true);
    assert_eq!(database.get_file_with_path(&fp("foo")), None);
    env.set_fail_opens(false);
    assert_eq!(database.get_file_with_path(&fp("foo")), Some(file_id));
    assert!(os(&f.path().append(b"hoge")).exists());
}
