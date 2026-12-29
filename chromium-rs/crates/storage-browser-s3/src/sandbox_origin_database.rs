// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/sandbox_origin_database.h` and `.cc`.
//!
//! The database maps each origin to a directory name in the sandboxed file
//! system. The mapping is stored in a LevelDB database, `Origins`, in the file
//! system directory. LevelDB is a third-party library, so the database is the
//! [`Db`] trait of `components-leveldb-proto-s1`, and opening, repairing and
//! rewriting it is [`RepairableEnv`], which the caller supplies. The directories
//! of origins are on the disk, and are handled with `std::fs`.
//!
//! Differences from the C++:
//!
//! - The C++ default environment, used when `env_override` is null, reads
//!   LevelDB's files on the disk. This port has no LevelDB file format, so the
//!   caller always supplies the environment.
//! - `IndicatesCorruption` recognizes only `Corruption` statuses. The C++ also
//!   recognizes an IO error from opening a missing MANIFEST file, which needs
//!   the errno and method of the status, and the port's status has neither.
//! - The check that the database directory exists in the repair path uses
//!   [`RepairableEnv::exists`] instead of a directory listing of the disk.
//! - `UMA_HISTOGRAM_ENUMERATION` records into the [`Histograms`] given to the
//!   constructor. Log lines and `base::debug::DumpWithoutCrashing` are not
//!   ported.
//! - A stored origin that is not valid UTF-8 cannot be a `String`. The listing
//!   then fails, as for a corrupt database, instead of returning the bytes.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use components_leveldb_proto_s1::leveldb::{Db, DbEnv, Options, Status, WriteBatch, WriteOptions};
use components_sync_s5::sandbox_origin_database_interface::{
    OriginRecord, SandboxOriginDatabaseInterface,
};

/// `kOriginDatabaseName`.
const ORIGIN_DATABASE_NAME: &str = "Origins";
/// `kOriginKeyPrefix`.
const ORIGIN_KEY_PREFIX: &[u8] = b"ORIGIN:";
/// `kSandboxOriginLastPathKey`.
const LAST_PATH_KEY: &[u8] = b"LAST_PATH";
/// `kSandboxOriginMinimumReportIntervalHours`.
const MINIMUM_REPORT_INTERVAL_HOURS: i64 = 1;
/// `kSandboxOriginInitStatusHistogramLabel`.
pub const INIT_STATUS_HISTOGRAM: &str = "FileSystem.OriginDatabaseInit";
/// `kSandboxOriginDatabaseRepairHistogramLabel`.
pub const REPAIR_HISTOGRAM: &str = "FileSystem.OriginDatabaseRepair";

/// `InitSandboxOriginStatus`, the values that the init histogram records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InitSandboxOriginStatus {
    Ok = 0,
    Corruption = 1,
    IoError = 2,
    UnknownError = 3,
}

/// `SandboxOriginRepairResult`, the values that the repair histogram records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SandboxOriginRepairResult {
    Succeeded = 0,
    Failed = 1,
}

/// `RecoveryOption`. The C++ `DELETE_ON_CORRUPTION` option is not ported, see the
/// crate documentation. The variant names follow the C++ enum.
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecoveryOption {
    RepairOnCorruption,
    FailOnCorruption,
}

/// `InitOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InitOption {
    CreateIfNonexistent,
    FailIfNonexistent,
}

/// The part of LevelDB's environment that the origin database needs beyond
/// [`DbEnv`]: whether a database exists, repairing it, and rewriting it.
pub trait RepairableEnv: DbEnv {
    /// `base::PathExists` of the database path, in this environment.
    fn exists(&self, path: &Path) -> bool;

    /// `leveldb::RepairDB`. Returns the status of the repair.
    fn repair(&self, path: &Path, options: &Options) -> Status;

    /// `leveldb_env::RewriteDB`. Returns the rewritten database, or `None` when
    /// the rewrite failed.
    fn rewrite(&self, path: &Path, options: &Options) -> Option<Box<dyn Db>>;
}

/// `IndicatesCorruption`.
fn indicates_corruption(status: &Status) -> bool {
    status.is_corruption()
}

/// `OriginToOriginKey`.
fn origin_to_origin_key(origin: &[u8]) -> Vec<u8> {
    let mut key = ORIGIN_KEY_PREFIX.to_vec();
    key.extend_from_slice(origin);
    key
}

/// `StringToFilePath`: the bytes of a stored path, as a path on Linux.
fn string_to_file_path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(bytes))
}

/// `base::DeletePathRecursively`: a path that does not exist is deleted.
fn delete_path_recursively(path: &Path) -> bool {
    let result = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => true,
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

/// `base::CreateDirectory`: creates the directory and its parents, and succeeds
/// when it already exists.
fn create_directory(path: &Path) -> bool {
    fs::create_dir_all(path).is_ok()
}

/// `SandboxOriginDatabase`: maps origins to directory names. It is the
/// implementation of [`SandboxOriginDatabaseInterface`].
pub struct SandboxOriginDatabase {
    file_system_directory: PathBuf,
    env: Rc<dyn RepairableEnv>,
    db: Option<Box<dyn Db>>,
    /// `last_reported_time_`. The null time until the first report.
    last_reported_time: Time,
    histograms: Histograms,
    /// The time of the report, as `base::Time::Now()`.
    now: fn() -> Time,
}

impl SandboxOriginDatabase {
    /// `SandboxOriginDatabase(file_system_directory, env_override)`.
    ///
    /// `now` gives the time of the clock that throttles the init reports. Use
    /// `Time::now` for the real clock.
    pub fn new(
        file_system_directory: PathBuf,
        env: Rc<dyn RepairableEnv>,
        histograms: Histograms,
        now: fn() -> Time,
    ) -> Self {
        Self {
            file_system_directory,
            env,
            db: None,
            last_reported_time: Time::default(),
            histograms,
            now,
        }
    }

    /// `GetDatabasePath`.
    fn get_database_path(&self) -> PathBuf {
        self.file_system_directory.join(ORIGIN_DATABASE_NAME)
    }

    /// `Init`: opens the database if it is not open. On corruption, the
    /// recovery option decides whether the database is repaired or deleted.
    fn init(&mut self, init_option: InitOption, recovery_option: RecoveryOption) -> bool {
        if self.db.is_some() {
            return true;
        }
        let db_path = self.get_database_path();
        if init_option == InitOption::FailIfNonexistent && !self.env.exists(&db_path) {
            return false;
        }
        let options = self.open_options();
        let status = match self.env.open(&db_path, &options) {
            Ok(db) => {
                self.db = Some(db);
                Status::default()
            }
            Err(status) => status,
        };
        self.report_init_status(&status);
        if status.is_ok() {
            return true;
        }
        self.handle_error(&status);
        // Only try to repair (or delete) the database if it is corrupt. Other
        // errors, e.g. from running out of file descriptors, may be transient.
        if !indicates_corruption(&status) {
            return false;
        }
        match recovery_option {
            RecoveryOption::FailOnCorruption => false,
            RecoveryOption::RepairOnCorruption => {
                if self.repair_database(&db_path) {
                    self.histograms.record(
                        REPAIR_HISTOGRAM,
                        SandboxOriginRepairResult::Succeeded as i64,
                    );
                    return true;
                }
                self.drop_database_internal();
                self.histograms
                    .record(REPAIR_HISTOGRAM, SandboxOriginRepairResult::Failed as i64);
                self.delete_on_corruption(init_option)
            }
        }
    }

    /// The `DELETE_ON_CORRUPTION` case, which also follows a failed repair.
    fn delete_on_corruption(&mut self, init_option: InitOption) -> bool {
        if !delete_path_recursively(&self.file_system_directory) {
            return false;
        }
        if !create_directory(&self.file_system_directory) {
            return false;
        }
        self.init(init_option, RecoveryOption::FailOnCorruption)
    }

    /// The options that open the database.
    fn open_options(&self) -> Options {
        Options {
            create_if_missing: true,
            // Use the minimum, as `max_open_files = 0` does in C++.
            max_open_files: 0,
            env: Some(Rc::clone(&self.env) as Rc<dyn DbEnv>),
            ..Options::default()
        }
    }

    /// `RepairDatabase`: repairs the database at `db_path`, then checks that
    /// the stored origins match the directories on the disk.
    fn repair_database(&mut self, db_path: &Path) -> bool {
        assert!(self.db.is_none(), "CHECK(!db_.get())");
        let options = Options {
            max_open_files: 0,
            env: Some(Rc::clone(&self.env) as Rc<dyn DbEnv>),
            ..Options::default()
        };
        if !self.env.repair(db_path, &options).is_ok()
            || !self.init(
                InitOption::FailIfNonexistent,
                RecoveryOption::FailOnCorruption,
            )
        {
            return false;
        }

        // See if the repaired entries match with what we have on disk.
        let Some(mut directories) = self.list_directories() else {
            return false;
        };
        // The database directory must exist. The C++ looks for it among the
        // directories on the disk, which is `exists` here.
        if !self.env.exists(&self.get_database_path()) {
            // The C++ reports this state and fails the repair.
            return false;
        }
        directories.remove(OsStr::new(ORIGIN_DATABASE_NAME));

        let mut origins = Vec::new();
        if !self.list_all_origins_internal(&mut origins) {
            return false;
        }

        // Delete any obsolete entries from the origins database.
        for record in &origins {
            // An entry without a directory is removed from the database.
            let has_directory = directories.remove(record.path.as_os_str());
            if !has_directory && !self.remove_path_for_origin_internal(record.origin.as_bytes()) {
                return false;
            }
        }

        // Delete any directories not listed in the origins database.
        for dir in &directories {
            if !delete_path_recursively(&self.file_system_directory.join(dir)) {
                return false;
            }
        }
        true
    }

    /// The directory names in the file system directory, as the C++ enumerator
    /// lists them: directories only, not recursive. An error fails the listing.
    fn list_directories(&self) -> Option<BTreeSet<OsString>> {
        let entries = fs::read_dir(&self.file_system_directory).ok()?;
        let mut directories = BTreeSet::new();
        for entry in entries {
            let entry = entry.ok()?;
            let file_type = entry.file_type().ok()?;
            if file_type.is_dir() {
                directories.insert(entry.file_name());
            }
        }
        Some(directories)
    }

    /// `HandleError`: closes the database after an error.
    fn handle_error(&mut self, _status: &Status) {
        self.db = None;
    }

    /// `DropDatabase`: releases the database. Used internally too.
    fn drop_database_internal(&mut self) {
        self.db = None;
    }

    /// `ReportInitStatus`: records the status of opening the database, at most
    /// once in each reporting interval.
    fn report_init_status(&mut self, status: &Status) {
        let now = (self.now)();
        let minimum_interval = TimeDelta::from_hours(MINIMUM_REPORT_INTERVAL_HOURS);
        if self.last_reported_time + minimum_interval >= now {
            return;
        }
        self.last_reported_time = now;
        let value = if status.is_ok() {
            InitSandboxOriginStatus::Ok
        } else if status.is_corruption() {
            InitSandboxOriginStatus::Corruption
        } else if status.is_io_error() {
            InitSandboxOriginStatus::IoError
        } else {
            InitSandboxOriginStatus::UnknownError
        };
        self.histograms.record(INIT_STATUS_HISTOGRAM, value as i64);
    }

    /// `GetLastPathNumber`: the number of the last path that was handed out. A
    /// new database gets the number -1.
    fn get_last_path_number(&mut self) -> Option<i32> {
        let mut number_string = Vec::new();
        let status = self.db.as_ref()?.get(LAST_PATH_KEY, &mut number_string);
        if status.is_ok() {
            return parse_leveldb_int(&number_string);
        }
        if !status.is_not_found() {
            self.handle_error(&status);
            return None;
        }
        // Verify that this is a totally new database, and initialize it.
        let db = self.db.as_mut()?;
        if !db.entries_from(&[]).is_empty() {
            // DB was not empty, but had no last path number.
            return None;
        }
        // This is always the first write into the database.
        let mut batch = WriteBatch::default();
        batch.put(LAST_PATH_KEY, b"-1");
        let status = db.write(WriteOptions::default(), &batch);
        if !status.is_ok() {
            self.handle_error(&status);
            return None;
        }
        Some(-1)
    }

    /// Returns the open database, or `None` after `init` fails.
    fn open_db(&self) -> Option<&dyn Db> {
        self.db.as_deref()
    }

    /// `HasOriginPath`, with the origin as bytes.
    fn has_origin_path_bytes(&mut self, origin: &[u8]) -> bool {
        if !self.init(
            InitOption::FailIfNonexistent,
            RecoveryOption::RepairOnCorruption,
        ) {
            return false;
        }
        if origin.is_empty() {
            return false;
        }
        let mut path = Vec::new();
        let Some(db) = self.open_db() else {
            return false;
        };
        let status = db.get(&origin_to_origin_key(origin), &mut path);
        if status.is_ok() {
            return true;
        }
        if status.is_not_found() {
            return false;
        }
        self.handle_error(&status);
        false
    }

    /// `GetPathForOrigin`: the directory of the origin. A new origin gets the
    /// next number. The origin must not be empty.
    fn get_path_for_origin_bytes(&mut self, origin: &[u8], directory: &mut PathBuf) -> bool {
        if !self.init(
            InitOption::CreateIfNonexistent,
            RecoveryOption::RepairOnCorruption,
        ) {
            return false;
        }
        if origin.is_empty() {
            return false;
        }
        let origin_key = origin_to_origin_key(origin);
        let mut path_string = Vec::new();
        let status = match self.open_db() {
            Some(db) => db.get(&origin_key, &mut path_string),
            None => return false,
        };
        let status = if status.is_not_found() {
            let Some(last_path_number) = self.get_last_path_number() else {
                return false;
            };
            // `StringPrintf("%03u", last_path_number + 1)`. The C++ prints the
            // value as an unsigned int.
            let next = (last_path_number as u32).wrapping_add(1);
            path_string = format!("{next:03}").into_bytes();
            // Store both back as a single transaction.
            let mut batch = WriteBatch::default();
            batch.put(LAST_PATH_KEY, &path_string);
            batch.put(&origin_key, &path_string);
            let Some(db) = self.db.as_mut() else {
                return false;
            };
            let status = db.write(WriteOptions::default(), &batch);
            if !status.is_ok() {
                self.handle_error(&status);
                return false;
            }
            status
        } else {
            status
        };
        if status.is_ok() {
            *directory = string_to_file_path(&path_string);
            return true;
        }
        self.handle_error(&status);
        false
    }

    /// `RemovePathForOrigin`, with the origin as bytes.
    fn remove_path_for_origin_bytes(&mut self, origin: &[u8]) -> bool {
        if !self.init(
            InitOption::CreateIfNonexistent,
            RecoveryOption::RepairOnCorruption,
        ) {
            return false;
        }
        self.remove_path_for_origin_internal(origin)
    }

    /// `RemovePathForOrigin` after the database is open.
    fn remove_path_for_origin_internal(&mut self, origin: &[u8]) -> bool {
        let mut batch = WriteBatch::default();
        batch.delete(&origin_to_origin_key(origin));
        let Some(db) = self.db.as_mut() else {
            return false;
        };
        let status = db.write(WriteOptions::default(), &batch);
        if status.is_ok() || status.is_not_found() {
            return true;
        }
        self.handle_error(&status);
        false
    }

    /// `ListAllOrigins`, into `origins`. Clears `origins` on failure.
    fn list_all_origins_internal(&mut self, origins: &mut Vec<OriginRecord>) -> bool {
        origins.clear();
        let Some(db) = self.db.as_ref() else {
            return false;
        };
        let mut result = Vec::new();
        for (key, value) in db.entries_from(ORIGIN_KEY_PREFIX) {
            if !key.starts_with(ORIGIN_KEY_PREFIX) {
                break;
            }
            let origin_bytes = &key[ORIGIN_KEY_PREFIX.len()..];
            // The origin of a database written by this class is text. A key
            // that is not text cannot be a `String`, so the listing fails.
            let Ok(origin) = std::str::from_utf8(origin_bytes) else {
                return false;
            };
            let path = string_to_file_path(&value);
            result.push(OriginRecord::new(origin, path));
        }
        *origins = result;
        true
    }

    /// `ListAllOrigins` with the open-if-needed step.
    fn list_all_origins_with_init(&mut self, origins: &mut Vec<OriginRecord>) -> bool {
        if !self.init(
            InitOption::CreateIfNonexistent,
            RecoveryOption::RepairOnCorruption,
        ) {
            origins.clear();
            return false;
        }
        self.list_all_origins_internal(origins)
    }
}

/// `base::StringToInt`: parses the text of a number, as the C++ parser accepts it.
fn parse_leveldb_int(bytes: &[u8]) -> Option<i32> {
    let text = std::str::from_utf8(bytes).ok()?;
    chromium_base::strings::string_to_int::<i32>(text)
}

impl SandboxOriginDatabaseInterface for SandboxOriginDatabase {
    /// `HasOriginPath`.
    fn has_origin_path(&mut self, origin: &str) -> bool {
        self.has_origin_path_bytes(origin.as_bytes())
    }

    /// `GetPathForOrigin`.
    fn get_path_for_origin(&mut self, origin: &str, directory: &mut PathBuf) -> bool {
        self.get_path_for_origin_bytes(origin.as_bytes(), directory)
    }

    /// `RemovePathForOrigin`.
    fn remove_path_for_origin(&mut self, origin: &str) -> bool {
        self.remove_path_for_origin_bytes(origin.as_bytes())
    }

    /// `ListAllOrigins`.
    fn list_all_origins(&mut self, origins: &mut Vec<OriginRecord>) -> bool {
        self.list_all_origins_with_init(origins)
    }

    /// `DropDatabase`.
    fn drop_database(&mut self) {
        self.drop_database_internal();
    }

    /// `RewriteDatabase`.
    fn rewrite_database(&mut self) {
        if !self.init(
            InitOption::FailIfNonexistent,
            RecoveryOption::FailOnCorruption,
        ) {
            return;
        }
        let db_path = self.get_database_path();
        let options = self.open_options();
        // The database may be closed after this, which the init calls handle.
        self.db = self.env.rewrite(&db_path, &options);
    }
}

#[cfg(test)]
mod tests;
