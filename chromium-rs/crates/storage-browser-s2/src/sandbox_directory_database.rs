// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/sandbox_directory_database.{h,cc}`: the
//! database that maps the files of a sandboxed file system to their backing
//! files in the data directory.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use chromium_base::metrics::Histograms;
use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use components_url_matcher_s1::file_system_usage_cache::USAGE_FILE_NAME;
use storage_browser_s1::file_path::FilePath;
use storage_browser_s1::file_system_util::{file_path_to_string, string_to_file_path, VirtualPath};

use crate::leveldb::{Db, Env, IoMethod, Options, Status, WriteBatch};

#[cfg(test)]
mod tests;

/// `SandboxDirectoryDatabase::FileId`. -1 is the invalid value, and 0 is the
/// root directory.
pub type FileId = i64;

/// `kDirectoryDatabaseName`: the database is in this directory of the data
/// directory.
const DIRECTORY_DATABASE_NAME: &str = "Paths";
const CHILD_LOOKUP_PREFIX: &[u8] = b"CHILD_OF:";
const CHILD_LOOKUP_SEPARATOR: &[u8] = b":";
const LAST_FILE_ID_KEY: &[u8] = b"LAST_FILE_ID";
const LAST_INTEGER_KEY: &[u8] = b"LAST_INTEGER";
/// `kSandboxDirectoryMinimumReportIntervalHours`.
const MINIMUM_REPORT_INTERVAL_HOURS: i64 = 1;
/// The name of the histogram for the result of opening the database.
const INIT_STATUS_HISTOGRAM_LABEL: &str = "FileSystem.DirectoryDatabaseInit";

/// `SandboxDirectoryInitStatus`. The values are recorded in UMA, so they are
/// not changed. `INIT_STATUS_MAX` is the bound of the histogram, not a sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SandboxDirectoryInitStatus {
    Ok,
    Corruption,
    IoError,
    UnknownError,
}

impl SandboxDirectoryInitStatus {
    fn sample(self) -> i64 {
        match self {
            Self::Ok => 0,
            Self::Corruption => 1,
            Self::IoError => 2,
            Self::UnknownError => 3,
        }
    }
}

/// `SandboxDirectoryDatabase::FileInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub parent_id: FileId,
    pub data_path: FilePath,
    /// `base::FilePath::StringType`: the name is bytes, which need not be UTF-8.
    pub name: Vec<u8>,
    /// Valid only for directories. For a file, the modification time of the
    /// backing file is used, since FileWriter gets the two out of sync.
    pub modification_time: Time,
}

impl Default for FileInfo {
    /// `FileInfo::FileInfo()`: the parent is the root.
    fn default() -> Self {
        Self {
            parent_id: 0,
            data_path: FilePath::default(),
            name: Vec::new(),
            modification_time: Time::default(),
        }
    }
}

impl FileInfo {
    /// A directory has no data path.
    pub fn is_directory(&self) -> bool {
        self.data_path.is_empty()
    }
}

/// `SandboxDirectoryDatabase::RecoveryOption`. The C++ class is a friend of
/// `ObfuscatedFileUtil`, which may pass any of these, so they are all public.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryOption {
    DeleteOnCorruption,
    RepairOnCorruption,
    FailOnCorruption,
}

/// `SandboxDirectoryDatabase`. The class does no file I/O on the backing files
/// except through the database; it only creates path entries in it.
pub struct SandboxDirectoryDatabase {
    filesystem_data_directory: FilePath,
    env: Rc<dyn Env>,
    histograms: Histograms,
    /// `db_`. Absent when the database is closed.
    db: Option<Box<dyn Db>>,
    last_reported_time: Time,
}

impl SandboxDirectoryDatabase {
    /// The constructor. `env` is the environment that opens the database, which
    /// is the C++ `env_override` when one is given. `histograms` receives the
    /// init-status samples.
    pub fn new(
        filesystem_data_directory: FilePath,
        env: Rc<dyn Env>,
        histograms: Histograms,
    ) -> Self {
        Self {
            filesystem_data_directory,
            env,
            histograms,
            db: None,
            last_reported_time: Time::default(),
        }
    }

    /// `GetChildWithName`. Returns the id of the child of `parent_id` that is
    /// called `name`.
    pub fn get_child_with_name(&mut self, parent_id: FileId, name: &[u8]) -> Option<FileId> {
        if !self.init(RecoveryOption::RepairOnCorruption) {
            return None;
        }
        let child_key = get_child_lookup_key(parent_id, name);
        match self.db_get(&child_key) {
            Ok(child_id_string) => {
                // LOG(ERROR) "Hit database corruption!" is left out.
                parse_i64(&child_id_string)
            }
            Err(status) if status.is_not_found() => None,
            Err(status) => {
                self.handle_error(&status);
                None
            }
        }
    }

    /// `GetFileWithPath`. Walks the components of `path` from the root.
    pub fn get_file_with_path(&mut self, path: &FilePath) -> Option<FileId> {
        let mut local_id: FileId = 0;
        for path_component in VirtualPath::get_components(path) {
            if path_component == b"/" {
                continue;
            }
            local_id = self.get_child_with_name(local_id, &path_component)?;
        }
        Some(local_id)
    }

    /// `ListChildren`. Succeeds with no children when `parent_id` does not
    /// exist.
    pub fn list_children(&mut self, parent_id: FileId) -> Option<Vec<FileId>> {
        if !self.init(RecoveryOption::RepairOnCorruption) {
            return None;
        }
        let child_key_prefix = get_child_listing_key_prefix(parent_id);
        let mut children = Vec::new();
        for (key, value) in self.db_entries_from(&child_key_prefix) {
            if !key.starts_with(&child_key_prefix) {
                break;
            }
            // LOG(ERROR) "Hit database corruption!" is left out.
            children.push(parse_i64(&value)?);
        }
        Some(children)
    }

    /// `GetFileInfo`. The root is found even before the first file is created.
    pub fn get_file_info(&mut self, file_id: FileId) -> Option<FileInfo> {
        if !self.init(RecoveryOption::RepairOnCorruption) {
            return None;
        }
        let file_key = get_file_lookup_key(file_id);
        match self.db_get(&file_key) {
            Ok(file_data_string) => {
                let info = file_info_from_pickle(PickleIterator::with_data(&file_data_string))?;
                if !verify_data_path(&info.data_path) {
                    // LOG(ERROR) "Resolved data path is invalid" is left out.
                    return None;
                }
                Some(info)
            }
            Err(status) => {
                // Special-case the root, for databases that have not been
                // initialized yet.
                if status.is_not_found() && file_id == 0 {
                    return Some(FileInfo {
                        parent_id: 0,
                        data_path: FilePath::default(),
                        name: Vec::new(),
                        modification_time: now(),
                    });
                }
                self.handle_error(&status);
                None
            }
        }
    }

    /// `AddFileInfo`. Adds `info` under its parent and returns the new id.
    pub fn add_file_info(&mut self, info: &FileInfo) -> Result<FileId, FileError> {
        if !self.init(RecoveryOption::RepairOnCorruption) {
            return Err(FileError::FAILED);
        }
        let child_key = get_child_lookup_key(info.parent_id, &info.name);
        match self.db_get(&child_key) {
            Ok(_) => {
                // LOG(ERROR) "File exists already!" is left out.
                return Err(FileError::EXISTS);
            }
            Err(status) if !status.is_not_found() => {
                self.handle_error(&status);
                return Err(FileError::NOT_FOUND);
            }
            Err(_) => {}
        }

        if !self.is_directory(info.parent_id) {
            // LOG(ERROR) "New parent directory is a file!" is left out.
            return Err(FileError::NOT_A_DIRECTORY);
        }

        // This would be a fine place to limit the number of files in a
        // directory, if we decide to add that restriction.

        let Some(last_id) = self.get_last_file_id() else {
            return Err(FileError::FAILED);
        };
        // C++ `++temp_id`. An overflow is reported as a failure.
        let Some(temp_id) = last_id.checked_add(1) else {
            return Err(FileError::FAILED);
        };

        let mut batch = WriteBatch::default();
        if !add_file_info_helper(info, temp_id, &mut batch) {
            return Err(FileError::FAILED);
        }

        batch.put(last_file_id_key(), &number_bytes(temp_id));
        if !self.write_batch(&batch) {
            return Err(FileError::FAILED);
        }
        Ok(temp_id)
    }

    /// `RemoveFileInfo`. A directory is removed only when it has no children.
    pub fn remove_file_info(&mut self, file_id: FileId) -> bool {
        if !self.init(RecoveryOption::RepairOnCorruption) {
            return false;
        }
        let mut batch = WriteBatch::default();
        if !self.remove_file_info_helper(file_id, &mut batch) {
            return false;
        }
        self.write_batch(&batch)
    }

    /// `UpdateFileInfo`. Does a full update of the entry, which is what a move
    /// or a rename uses. To change only the modification time, use
    /// [`Self::update_modification_time`].
    pub fn update_file_info(&mut self, file_id: FileId, new_info: &FileInfo) -> bool {
        if !self.init(RecoveryOption::RepairOnCorruption) {
            return false;
        }
        debug_assert!(file_id != 0); // The root cannot be removed; delete the database instead.
        let Some(old_info) = self.get_file_info(file_id) else {
            return false;
        };
        if old_info.parent_id != new_info.parent_id && !self.is_directory(new_info.parent_id) {
            return false;
        }
        if old_info.parent_id != new_info.parent_id || old_info.name != new_info.name {
            // Check for name clashes.
            if self
                .get_child_with_name(new_info.parent_id, &new_info.name)
                .is_some()
            {
                // LOG(ERROR) "Name collision on move." is left out.
                return false;
            }
        }
        let mut batch = WriteBatch::default();
        if !self.remove_file_info_helper(file_id, &mut batch)
            || !add_file_info_helper(new_info, file_id, &mut batch)
        {
            return false;
        }
        self.write_batch(&batch)
    }

    /// `UpdateModificationTime`. Writes the entry again with the new time.
    pub fn update_modification_time(&mut self, file_id: FileId, modification_time: Time) -> bool {
        let Some(mut info) = self.get_file_info(file_id) else {
            return false;
        };
        info.modification_time = modification_time;
        let pickle = pickle_from_file_info(&info);
        let file_key = get_file_lookup_key(file_id);
        let status = self.db_put(&file_key, &pickle.as_bytes());
        if !status.is_ok() {
            self.handle_error(&status);
            return false;
        }
        true
    }

    /// `OverwritingMoveFile`. Moves the data path of the file `src_file_id` to
    /// the file `dest_file_id`, which loses its own data path, and removes the
    /// source, in one write. Directories are refused.
    pub fn overwriting_move_file(&mut self, src_file_id: FileId, dest_file_id: FileId) -> bool {
        let Some(src_file_info) = self.get_file_info(src_file_id) else {
            return false;
        };
        let Some(mut dest_file_info) = self.get_file_info(dest_file_id) else {
            return false;
        };
        if src_file_info.is_directory() || dest_file_info.is_directory() {
            return false;
        }
        let mut batch = WriteBatch::default();
        // This is the only field that really gets moved over; if you add fields
        // to FileInfo, e.g. ctime, they might need to be copied here.
        dest_file_info.data_path = src_file_info.data_path;
        if !self.remove_file_info_helper(src_file_id, &mut batch) {
            return false;
        }
        let pickle = pickle_from_file_info(&dest_file_info);
        batch.put(&get_file_lookup_key(dest_file_id), &pickle.as_bytes());
        self.write_batch(&batch)
    }

    /// `GetNextInteger`. Produces 0, 1, 2 and so on. The state is kept across
    /// the creation and destruction of the database objects.
    pub fn get_next_integer(&mut self) -> Option<i64> {
        if !self.init(RecoveryOption::RepairOnCorruption) {
            return None;
        }
        match self.db_get(last_integer_key()) {
            Ok(int_string) => {
                let temp = parse_i64(&int_string)?;
                // C++ `++temp`. An overflow is reported as a failure.
                let next = temp.checked_add(1)?;
                let status = self.db_put(last_integer_key(), &number_bytes(next));
                if !status.is_ok() {
                    self.handle_error(&status);
                    return None;
                }
                Some(next)
            }
            Err(status) if !status.is_not_found() => {
                self.handle_error(&status);
                None
            }
            Err(_) => {
                // The database must not yet exist; initialize it.
                if !self.store_default_values() {
                    return None;
                }
                self.get_next_integer()
            }
        }
    }

    /// `IsDirectory`. The root is a directory.
    pub fn is_directory(&mut self, file_id: FileId) -> bool {
        if file_id == 0 {
            return true;
        }
        match self.get_file_info(file_id) {
            Some(info) => info.is_directory(),
            None => false,
        }
    }

    /// `IsFileSystemConsistent`. Returns true if the database agrees with the
    /// local file system.
    pub fn is_file_system_consistent(&mut self) -> bool {
        if !self.init(RecoveryOption::FailOnCorruption) {
            return false;
        }
        let path = self.filesystem_data_directory.clone();
        let mut helper = DatabaseCheckHelper::new(path);
        helper.is_file_system_consistent(self)
    }

    /// `DestroyDatabase`. Completely deletes the contents of the database.
    pub fn destroy_database(&mut self) -> bool {
        self.db = None;
        let path = self.database_path();
        let options = Options::default();
        // LOG(WARNING) "Failed to destroy a database" is left out.
        self.env.destroy(&path, &options).is_ok()
    }

    /// The path of the database, as the bytes of the file path.
    fn database_path(&self) -> Vec<u8> {
        file_path_to_string(
            &self
                .filesystem_data_directory
                .append(DIRECTORY_DATABASE_NAME.as_bytes()),
        )
    }

    /// `Init`. Opens the database if it is not open. On corruption, the
    /// `recovery_option` decides whether it is repaired, deleted, or left.
    fn init(&mut self, recovery_option: RecoveryOption) -> bool {
        if self.db.is_some() {
            return true;
        }

        let path = self.database_path();
        let options = Options {
            create_if_missing: true,
            max_open_files: 0, // Use the minimum.
            reuse_logs: None,
        };
        let status = match self.env.open(&path, &options) {
            Ok(db) => {
                self.db = Some(db);
                Status::Ok
            }
            Err(status) => status,
        };
        self.report_init_status(&status);
        if status.is_ok() {
            return true;
        }
        self.handle_error(&status);

        // Only try to repair (or delete) the database if it is corrupt. Other
        // errors, e.g. from running out of file descriptors, may be transient,
        // and repairing a database that can't be read right now can lose its
        // contents.
        if !indicates_corruption(&status) {
            return false;
        }

        match recovery_option {
            RecoveryOption::FailOnCorruption => false,
            RecoveryOption::RepairOnCorruption => {
                // LOG(WARNING) "Attempting to repair." is left out.
                if self.repair_database(&path) {
                    return true;
                }
                // LOG(WARNING) "Failed to repair." is left out.
                self.delete_on_corruption(&options)
            }
            RecoveryOption::DeleteOnCorruption => self.delete_on_corruption(&options),
        }
    }

    /// The `DELETE_ON_CORRUPTION` branch of `Init`: deletes the database, makes
    /// the data directory and opens the database again, which must now fail on
    /// corruption, not repair.
    fn delete_on_corruption(&mut self, options: &Options) -> bool {
        // LOG(WARNING) "Clearing SandboxDirectoryDatabase." is left out.
        if !self
            .env
            .delete_db(&self.filesystem_data_directory, options)
            .is_ok()
        {
            return false;
        }
        if fs::create_dir_all(os_path(&self.filesystem_data_directory)).is_err() {
            return false;
        }
        self.init(RecoveryOption::FailOnCorruption)
    }

    /// `RepairDatabase`. Repairs the database at `db_path` and checks that the
    /// result is consistent. A database that cannot be repaired or is not
    /// consistent is closed.
    fn repair_database(&mut self, db_path: &[u8]) -> bool {
        debug_assert!(self.db.is_none());
        let options = Options {
            reuse_logs: Some(false),
            max_open_files: 0, // Use the minimum.
            create_if_missing: false,
        };
        if !self.env.repair(db_path, &options).is_ok() {
            return false;
        }
        if !self.init(RecoveryOption::FailOnCorruption) {
            return false;
        }
        if self.is_file_system_consistent() {
            return true;
        }
        self.db = None;
        false
    }

    /// `ReportInitStatus`. Records the result of opening the database, at most
    /// once in each reporting interval.
    fn report_init_status(&mut self, status: &Status) {
        let now = now();
        let minimum_interval = TimeDelta::from_hours(MINIMUM_REPORT_INTERVAL_HOURS);
        if self.last_reported_time + minimum_interval >= now {
            return;
        }
        self.last_reported_time = now;

        let sample = if status.is_ok() {
            SandboxDirectoryInitStatus::Ok
        } else if status.is_corruption() {
            SandboxDirectoryInitStatus::Corruption
        } else if status.is_io_error() {
            SandboxDirectoryInitStatus::IoError
        } else {
            SandboxDirectoryInitStatus::UnknownError
        };
        self.histograms
            .record(INIT_STATUS_HISTOGRAM_LABEL, sample.sample());
    }

    /// `StoreDefaultValues`. Writes the root and the counters into a new,
    /// empty database.
    fn store_default_values(&mut self) -> bool {
        // Verify that this is a totally new database, and initialize it.
        let Some(db) = self.db.as_ref() else {
            return false;
        };
        if !db.is_empty() {
            // LOG(ERROR) "File system origin database is corrupt!" is left out.
            return false;
        }
        // This is always the first write into the database. If we ever add a
        // version number, it should go in this transaction too.
        let root = FileInfo {
            parent_id: 0,
            data_path: FilePath::default(),
            name: Vec::new(),
            modification_time: now(),
        };
        let mut batch = WriteBatch::default();
        if !add_file_info_helper(&root, 0, &mut batch) {
            return false;
        }
        batch.put(last_file_id_key(), &number_bytes(0));
        batch.put(last_integer_key(), &number_bytes(-1));
        self.write_batch(&batch)
    }

    /// `GetLastFileId`.
    fn get_last_file_id(&mut self) -> Option<FileId> {
        if !self.init(RecoveryOption::RepairOnCorruption) {
            return None;
        }
        match self.db_get(last_file_id_key()) {
            Ok(id_string) => parse_i64(&id_string),
            Err(status) if status.is_not_found() => {
                // The database must not yet exist; initialize it.
                if !self.store_default_values() {
                    return None;
                }
                Some(0)
            }
            Err(status) => {
                self.handle_error(&status);
                None
            }
        }
    }

    /// `RemoveFileInfoHelper`: adds the deletes of the entry of `file_id` to
    /// `batch`. A directory must have no children.
    fn remove_file_info_helper(&mut self, file_id: FileId, batch: &mut WriteBatch) -> bool {
        debug_assert!(file_id != 0); // The root cannot be removed; delete the database instead.
        let Some(info) = self.get_file_info(file_id) else {
            return false;
        };
        if info.is_directory() {
            // It is a directory: it must have no children.
            let Some(children) = self.list_children(file_id) else {
                return false;
            };
            if !children.is_empty() {
                return false;
            }
        }
        batch.delete(&get_child_lookup_key(info.parent_id, &info.name));
        batch.delete(&get_file_lookup_key(file_id));
        true
    }

    /// `HandleError`. Closes the database, so that the next call opens it
    /// again. The status is not logged.
    fn handle_error(&mut self, _status: &Status) {
        self.db = None;
    }

    /// Reads `key`. Fails with `Closed` when the database is not open.
    fn db_get(&self, key: &[u8]) -> Result<Vec<u8>, Status> {
        match self.db.as_ref() {
            Some(db) => db.get(key),
            None => Err(Status::Closed),
        }
    }

    /// Writes `key`. Fails with `Closed` when the database is not open.
    fn db_put(&mut self, key: &[u8], value: &[u8]) -> Status {
        match self.db.as_mut() {
            Some(db) => db.put(key, value),
            None => Status::Closed,
        }
    }

    /// The entries from `start`, in key order. Empty when the database is not
    /// open.
    fn db_entries_from(&self, start: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
        match self.db.as_ref() {
            Some(db) => db.entries_from(start),
            None => Vec::new(),
        }
    }

    /// Applies `batch`. An error closes the database and fails the call.
    fn write_batch(&mut self, batch: &WriteBatch) -> bool {
        let status = match self.db.as_mut() {
            Some(db) => db.write(batch),
            None => Status::Closed,
        };
        if status.is_ok() {
            return true;
        }
        self.handle_error(&status);
        false
    }
}

/// `PickleFromFileInfo`. The modification time is rounded down to whole
/// seconds, to match the time that a real file has.
fn pickle_from_file_info(info: &FileInfo) -> Pickle {
    let time = time_from_seconds_since_unix_epoch(
        seconds_since_unix_epoch(info.modification_time).floor(),
    );
    let data_path = file_path_to_string(&info.data_path);
    let name = file_path_to_string(&FilePath::from_bytes(info.name.clone()));

    let mut pickle = Pickle::new();
    pickle.write_i64(info.parent_id);
    pickle.write_string(&data_path);
    pickle.write_string(&name);
    pickle.write_i64(time.since_origin().in_micros());
    pickle
}

/// `FileInfoFromPickle`. Returns `None` when the pickle cannot be read; the C++
/// writes into `info` before it fails, but its callers do not use `info` then.
fn file_info_from_pickle(mut iter: PickleIterator<'_>) -> Option<FileInfo> {
    let parent_id = iter.read_i64()?;
    let data_path = iter.read_string()?;
    let name = iter.read_string()?;
    let internal_time = iter.read_i64()?;
    Some(FileInfo {
        parent_id,
        data_path: string_to_file_path(data_path),
        name: string_to_file_path(name).value().to_vec(),
        modification_time: Time::from_origin(TimeDelta::from_micros(internal_time)),
    })
}

/// `GetChildLookupKey`: `CHILD_OF:<parent>:<name>`.
fn get_child_lookup_key(parent_id: FileId, child_name: &[u8]) -> Vec<u8> {
    let name = file_path_to_string(&FilePath::from_bytes(child_name.to_vec()));
    let mut key = CHILD_LOOKUP_PREFIX.to_vec();
    key.extend_from_slice(&number_bytes(parent_id));
    key.extend_from_slice(CHILD_LOOKUP_SEPARATOR);
    key.extend_from_slice(&name);
    key
}

/// `GetChildListingKeyPrefix`: `CHILD_OF:<parent>:`, which the children of the
/// directory share.
fn get_child_listing_key_prefix(parent_id: FileId) -> Vec<u8> {
    let mut key = CHILD_LOOKUP_PREFIX.to_vec();
    key.extend_from_slice(&number_bytes(parent_id));
    key.extend_from_slice(CHILD_LOOKUP_SEPARATOR);
    key
}

/// `LastFileIdKey`.
fn last_file_id_key() -> &'static [u8] {
    LAST_FILE_ID_KEY
}

/// `LastIntegerKey`.
fn last_integer_key() -> &'static [u8] {
    LAST_INTEGER_KEY
}

/// `GetFileLookupKey`: the decimal id.
fn get_file_lookup_key(file_id: FileId) -> Vec<u8> {
    number_bytes(file_id)
}

/// The decimal form of a number, as `base::NumberToString` writes it.
fn number_bytes(value: i64) -> Vec<u8> {
    value.to_string().into_bytes()
}

/// `base::StringToInt64` on bytes. Bytes that are not UTF-8 are not a number.
fn parse_i64(bytes: &[u8]) -> Option<i64> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(string_to_int::<i64>)
}

/// `IndicatesCorruption`: whether `status`, from opening the database, says that
/// the database is corrupt. A missing manifest is an I/O error with the file
/// error "not found", not a corruption.
fn indicates_corruption(status: &Status) -> bool {
    if status.is_corruption() {
        return true;
    }
    matches!(
        status,
        Status::IoError {
            method: IoMethod::NewSequentialFile,
            error: FileError::NOT_FOUND,
        }
    )
}

/// `VerifyDataPath`. Returns true if `data_path` has no parent reference, is
/// relative, and does not point at the database or the usage file.
fn verify_data_path(data_path: &FilePath) -> bool {
    // `data_path` should not contain any ".." and should be a relative path (to
    // the filesystem_data_directory_).
    if data_path.references_parent() || data_path.is_absolute() {
        return false;
    }
    // See if it's not pointing to the special system paths.
    let excludes = [
        FilePath::from_utf8_unsafe(DIRECTORY_DATABASE_NAME),
        FilePath::from_utf8_unsafe(USAGE_FILE_NAME),
    ];
    for exclude in &excludes {
        if data_path == exclude || exclude.is_parent(data_path) {
            return false;
        }
    }
    true
}

/// `AddFileInfoHelper`. Adds the puts of `info` at `file_id` to `batch`. This
/// does very few safety checks.
fn add_file_info_helper(info: &FileInfo, file_id: FileId, batch: &mut WriteBatch) -> bool {
    if !verify_data_path(&info.data_path) {
        // LOG(ERROR) "Invalid data path is given" is left out.
        return false;
    }
    let id_string = get_file_lookup_key(file_id);
    if file_id == 0 {
        // The root directory doesn't need to be looked up by path from its parent.
        debug_assert!(info.parent_id == 0);
        debug_assert!(info.data_path.is_empty());
    } else {
        let child_key = get_child_lookup_key(info.parent_id, &info.name);
        batch.put(&child_key, &id_string);
    }
    let pickle = pickle_from_file_info(info);
    batch.put(&id_string, &pickle.as_bytes());
    true
}

/// `base::Time::Now()`.
fn now() -> Time {
    match SystemTime::now().duration_since(SystemTime::UNIX_EPOCH) {
        Ok(since_epoch) => {
            let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
            Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
        }
        Err(before_epoch) => {
            let micros = i64::try_from(before_epoch.duration().as_micros()).unwrap_or(i64::MAX);
            Time::UNIX_EPOCH - TimeDelta::from_micros(micros)
        }
    }
}

/// `Time::InSecondsFSinceUnixEpoch`.
fn seconds_since_unix_epoch(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_secs_f64()
}

/// `Time::FromSecondsSinceUnixEpoch`.
fn time_from_seconds_since_unix_epoch(seconds: f64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs_f64(seconds)
}

/// The path of a file path, for the operating system.
fn os_path(path: &FilePath) -> PathBuf {
    PathBuf::from(std::ffi::OsString::from_vec(path.value().to_vec()))
}

/// `DatabaseCheckHelper`. Checks the database against the data directory. It
/// works on the database through [`SandboxDirectoryDatabase`], in the order of
/// `ScanDatabase`, `ScanDirectory` and `ScanHierarchy`.
struct DatabaseCheckHelper {
    /// `path_`: the data directory.
    path: FilePath,
    /// The data paths of the files in the database, which must be unique.
    files_in_db: BTreeSet<Vec<u8>>,
    num_directories_in_db: usize,
    num_files_in_db: usize,
    num_hierarchy_links_in_db: usize,
    last_file_id: FileId,
    last_integer: FileId,
}

impl DatabaseCheckHelper {
    /// The constructor.
    fn new(path: FilePath) -> Self {
        debug_assert!(!path.is_empty() && os_path(&path).is_dir());
        Self {
            path,
            files_in_db: BTreeSet::new(),
            num_directories_in_db: 0,
            num_files_in_db: 0,
            num_hierarchy_links_in_db: 0,
            last_file_id: -1,
            last_integer: -1,
        }
    }

    /// `IsFileSystemConsistent`.
    fn is_file_system_consistent(&mut self, dir_db: &mut SandboxDirectoryDatabase) -> bool {
        self.is_database_empty(dir_db)
            || (self.scan_database(dir_db) && self.scan_directory() && self.scan_hierarchy(dir_db))
    }

    /// `IsDatabaseEmpty`. An absent database is not treated as empty.
    fn is_database_empty(&self, dir_db: &SandboxDirectoryDatabase) -> bool {
        match dir_db.db.as_ref() {
            Some(db) => db.is_empty(),
            None => false,
        }
    }

    /// `ScanDatabase`. Checks every entry once, so that each file has a unique
    /// backing file, and removes the entries of files that are missing.
    fn scan_database(&mut self, dir_db: &mut SandboxDirectoryDatabase) -> bool {
        // The entries are read first, and the database is changed after the scan.
        let Some(entries) = dir_db.db.as_ref().map(|db| db.entries_from(&[])) else {
            return false;
        };
        let mut max_file_id: FileId = -1;
        let mut file_ids = BTreeSet::new();
        let mut files_to_remove = Vec::new();
        for (key, value) in entries {
            if key.starts_with(CHILD_LOOKUP_PREFIX) {
                // key: "CHILD_OF:<parent_id>:<name>", value: "<child_id>"
                self.num_hierarchy_links_in_db = self.num_hierarchy_links_in_db.wrapping_add(1);
            } else if key == LAST_FILE_ID_KEY {
                // key: "LAST_FILE_ID", value: "<last_file_id>"
                if self.last_file_id >= 0 {
                    return false;
                }
                match parse_i64(&value) {
                    Some(last_file_id) => self.last_file_id = last_file_id,
                    None => return false,
                }
                if self.last_file_id < 0 {
                    return false;
                }
            } else if key == last_integer_key() {
                // key: "LAST_INTEGER", value: "<last_integer>"
                if self.last_integer >= 0 {
                    return false;
                }
                match parse_i64(&value) {
                    Some(last_integer) => self.last_integer = last_integer,
                    None => return false,
                }
            } else {
                // key: "<entry_id>", value: "<pickled FileInfo>"
                let Some(file_info) = file_info_from_pickle(PickleIterator::with_data(&value))
                else {
                    return false;
                };
                let Some(file_id) = parse_i64(&key).filter(|&id| id >= 0) else {
                    return false;
                };

                if max_file_id < file_id {
                    max_file_id = file_id;
                }
                if !file_ids.insert(file_id) {
                    return false;
                }

                if file_info.is_directory() {
                    self.num_directories_in_db = self.num_directories_in_db.wrapping_add(1);
                } else {
                    // Ensure any pair of file entry don't share their data_path.
                    if !self
                        .files_in_db
                        .insert(file_info.data_path.value().to_vec())
                    {
                        return false;
                    }

                    // Ensure the backing file exists as a normal file. As
                    // `base::GetFileInfo` uses stat, a symbolic link is judged by
                    // its target, so a link to a regular file is a normal file.
                    let backing_file = self.path.append(file_info.data_path.value());
                    let is_normal_file = match fs::metadata(os_path(&backing_file)) {
                        Ok(metadata) => !metadata.is_dir(),
                        Err(_) => false,
                    };
                    if !is_normal_file {
                        files_to_remove.push(file_id);
                        self.files_in_db.remove(file_info.data_path.value());
                    } else {
                        self.num_files_in_db = self.num_files_in_db.wrapping_add(1);
                    }
                }
            }
        }

        for file_id in files_to_remove {
            if !dir_db.remove_file_info(file_id) {
                return false;
            }
            self.num_hierarchy_links_in_db = self.num_hierarchy_links_in_db.wrapping_sub(1);
        }

        // No constraint on the last integer is checked, as in the C++.
        max_file_id <= self.last_file_id
    }

    /// `ScanDirectory`. Walks the data directory, deletes the files that have no
    /// entry, and checks that every entry has a file.
    fn scan_directory(&mut self) -> bool {
        // A file with no entry is deleted here. An entry whose file is missing is
        // removed by ScanDatabase.
        let excludes = [
            FilePath::from_utf8_unsafe(DIRECTORY_DATABASE_NAME),
            FilePath::from_utf8_unsafe(USAGE_FILE_NAME),
        ];

        // Any path in `pending_directories` is relative to `path`.
        let mut pending_directories = vec![FilePath::default()];
        while let Some(dir_path) = pending_directories.pop() {
            let dir = if dir_path.is_empty() {
                self.path.clone()
            } else {
                self.path.append(dir_path.value())
            };

            // A directory that cannot be read yields no entries, as the
            // FileEnumerator does.
            let Ok(read_dir) = fs::read_dir(os_path(&dir)) else {
                continue;
            };
            for entry in read_dir {
                // An error ends the enumeration, as FileEnumerator::Next does.
                let Ok(entry) = entry else {
                    break;
                };
                let name = entry.file_name().into_vec();
                let absolute_file_path = dir.append(&name);
                // C++ AppendRelativePath fails when the path is not below `path`.
                if !self.path.is_parent(&absolute_file_path) {
                    return false;
                }
                let relative_file_path = if dir_path.is_empty() {
                    FilePath::from_bytes(name)
                } else {
                    dir_path.append(&name)
                };

                if excludes.contains(&relative_file_path) {
                    continue;
                }

                // `base::FileEnumerator` gets the type of an entry with stat, which
                // follows symbolic links. An entry whose stat fails is skipped, as
                // the C++ `continue`s past it.
                let Ok(metadata) = fs::metadata(os_path(&absolute_file_path)) else {
                    continue;
                };
                if metadata.is_dir() {
                    pending_directories.push(relative_file_path);
                    continue;
                }

                // Check if the file has a database entry.
                if !self.files_in_db.remove(relative_file_path.value())
                    && fs::remove_file(os_path(&absolute_file_path)).is_err()
                {
                    return false;
                }
            }
        }

        self.files_in_db.is_empty()
    }

    /// `ScanHierarchy`. Walks the directories from the root, and checks that each
    /// entry is linked to its parent, and that the counts match the database.
    fn scan_hierarchy(&mut self, dir_db: &mut SandboxDirectoryDatabase) -> bool {
        let mut visited_directories: usize = 0;
        let mut visited_files: usize = 0;
        let mut visited_links: usize = 0;

        let mut directories: Vec<FileId> = vec![0];

        // Check if the root directory exists as a directory.
        let Some(root_info) = dir_db.get_file_info(0) else {
            return false;
        };
        if root_info.parent_id != 0 || !root_info.is_directory() {
            return false;
        }

        while let Some(dir_id) = directories.pop() {
            visited_directories = visited_directories.wrapping_add(1);

            let Some(children) = dir_db.list_children(dir_id) else {
                return false;
            };
            for id in children {
                // Any directory must not have root directory as child.
                if id == 0 {
                    return false;
                }

                // Check if the child knows the parent as its parent.
                let Some(file_info) = dir_db.get_file_info(id) else {
                    return false;
                };
                if file_info.parent_id != dir_id {
                    return false;
                }

                // Check if the parent knows the name of its child correctly.
                let Some(file_id) = dir_db.get_child_with_name(dir_id, &file_info.name) else {
                    return false;
                };
                if file_id != id {
                    return false;
                }

                if file_info.is_directory() {
                    directories.push(id);
                } else {
                    visited_files = visited_files.wrapping_add(1);
                }
                visited_links = visited_links.wrapping_add(1);
            }
        }

        // Check if we've visited all database entries.
        self.num_directories_in_db == visited_directories
            && self.num_files_in_db == visited_files
            && self.num_hierarchy_links_in_db == visited_links
    }
}
