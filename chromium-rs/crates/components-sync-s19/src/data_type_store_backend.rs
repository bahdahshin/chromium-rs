// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/model/data_type_store_backend.h` and `.cc`.
//!
//! `DataTypeStoreBackend` stores the records of one data type in a key-value
//! database. The C++ uses leveldb. leveldb is not in the tree, so the database
//! and its environment are traits, [`LevelDb`] and [`LevelDbEnv`], which the
//! caller supplies. The in-memory database [`MemLevelDbEnv`] is a complete
//! implementation of them for tests and for [`DataTypeStoreBackend::create_in_memory_for_test`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_proto::components::sync::protocol::data_type_store_schema_descriptor::DataTypeStoreSchemaDescriptor;
use chromium_proto::wire::Message;
use components_sync_s1::base::deletion_origin::Location;
use components_sync_s2::model::model_error::{ModelError, ModelErrorType};

use components_sync_s5::data_type_store::{IdList, Record, RecordList};

/// `kInvalidSchemaVersion` of the C++ file.
const INVALID_SCHEMA_VERSION: i64 = -1;

/// `FROM_HERE` of this file.
macro_rules! from_here {
    () => {
        Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    };
}

thread_local! {
    static UMA_HISTOGRAMS: Histograms = Histograms::default();
}

/// The enumeration and exact-linear histograms that the backend recorded on
/// this thread.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.clone())
}

/// `leveldb::Status` as far as the backend looks at it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DbStatus {
    Ok,
    NotFound,
    Corruption,
    /// An I/O error. `file_error` is the `base::File::Error` of the failure
    /// when the status says which method failed, as
    /// `leveldb_env::ParseMethodAndError` reports it.
    IoError {
        file_error: Option<i32>,
    },
    /// Any other failure.
    Other,
}

impl DbStatus {
    /// `status.ok()`.
    pub fn is_ok(&self) -> bool {
        matches!(self, DbStatus::Ok)
    }
}

/// The options of `leveldb_env::Options` that the backend sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenOptions {
    pub create_if_missing: bool,
    pub paranoid_checks: bool,
    pub write_buffer_size: usize,
}

/// One open database (`leveldb::DB`). Keys are text, since the keys of the
/// store are record ids with ASCII prefixes. Methods take `&self`, so the
/// implementation keeps its state in cells.
pub trait LevelDb {
    /// `DB::Get`: the value of `key`, or the status of the failure.
    fn get(&self, key: &str) -> Result<Vec<u8>, DbStatus>;
    /// `DB::Put`.
    fn put(&self, key: &str, value: &[u8]) -> DbStatus;
    /// `DB::Write`: applies all operations of `batch` or none.
    fn write(&self, batch: &WriteBatch) -> DbStatus;
    /// `DB::NewIterator` after `Seek(start)`: all entries with a key of at
    /// least `start`, in key order, and the status of the iterator. The
    /// backend stops reading at the first key without its prefix.
    fn seek(&self, start: &str) -> (Vec<(String, Vec<u8>)>, DbStatus);
}

/// The environment of the database (`leveldb::Env`), which opens and destroys
/// databases at paths.
pub trait LevelDbEnv {
    /// `leveldb_env::OpenDB`. On failure the database is `None`.
    fn open(&self, path: &str, options: &OpenOptions) -> (DbStatus, Option<Box<dyn LevelDb>>);
    /// `leveldb::DestroyDB`.
    fn destroy(&self, path: &str) -> DbStatus;
}

/// The mapping of a status to histogram samples. It is in leveldb_env, which is
/// not in the tree, so the caller supplies it.
pub trait LevelDbStatusUma {
    /// `leveldb_env::GetLevelDBStatusUMAValue`.
    fn status_uma_value(&self, status: &DbStatus) -> i64;
    /// `leveldb_env::LEVELDB_STATUS_MAX`.
    fn status_uma_max(&self) -> i64;
    /// `-file_error` of an I/O error whose method is known, as the C++ records
    /// it. `None` if the status does not say which method failed.
    fn io_error_sample(&self, status: &DbStatus) -> Option<i64>;
}

/// A pending write (`leveldb::WriteBatch`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriteBatch {
    operations: Vec<BatchOperation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum BatchOperation {
    Put(String, Vec<u8>),
    Delete(String),
}

impl WriteBatch {
    /// `WriteBatch::Put`.
    pub fn put(&mut self, key: &str, value: &[u8]) {
        self.operations
            .push(BatchOperation::Put(key.to_string(), value.to_vec()));
    }

    /// `WriteBatch::Delete`.
    pub fn delete(&mut self, key: &str) {
        self.operations
            .push(BatchOperation::Delete(key.to_string()));
    }

    /// Applies the operations in order to `map`. This is what the in-memory
    /// database does with a batch.
    fn apply_to(&self, map: &mut BTreeMap<String, Vec<u8>>) {
        for operation in &self.operations {
            match operation {
                BatchOperation::Put(key, value) => {
                    map.insert(key.clone(), value.clone());
                }
                BatchOperation::Delete(key) => {
                    map.remove(key);
                }
            }
        }
    }
}

/// The in-memory database. Its state is shared with the environment, so a
/// database that is opened again at the same path sees the same records.
type MemDatabase = Rc<RefCell<BTreeMap<String, Vec<u8>>>>;

/// An in-memory environment (`leveldb_chrome::NewMemEnv`). It is complete in
/// itself, and it can be told to fail writes for tests.
#[derive(Default)]
pub struct MemLevelDbEnv {
    databases: RefCell<BTreeMap<String, MemDatabase>>,
    fail_writes: RefCell<bool>,
    corrupt_on_open: RefCell<bool>,
}

impl MemLevelDbEnv {
    /// A new environment with no databases.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes every write, and every open of a database that is corrupt, fail
    /// as the faulty environments of the tests do.
    pub fn set_fail_writes(&self, fail: bool) {
        *self.fail_writes.borrow_mut() = fail;
    }

    /// Makes every open of an existing database report corruption.
    pub fn set_corrupt_on_open(&self, corrupt: bool) {
        *self.corrupt_on_open.borrow_mut() = corrupt;
    }
}

struct MemDb {
    map: MemDatabase,
    fail_writes: bool,
}

impl LevelDb for MemDb {
    fn get(&self, key: &str) -> Result<Vec<u8>, DbStatus> {
        self.map
            .borrow()
            .get(key)
            .cloned()
            .ok_or(DbStatus::NotFound)
    }

    fn put(&self, key: &str, value: &[u8]) -> DbStatus {
        if self.fail_writes {
            return DbStatus::IoError { file_error: None };
        }
        self.map
            .borrow_mut()
            .insert(key.to_string(), value.to_vec());
        DbStatus::Ok
    }

    fn write(&self, batch: &WriteBatch) -> DbStatus {
        if self.fail_writes {
            return DbStatus::IoError { file_error: None };
        }
        batch.apply_to(&mut self.map.borrow_mut());
        DbStatus::Ok
    }

    fn seek(&self, start: &str) -> (Vec<(String, Vec<u8>)>, DbStatus) {
        let entries = self
            .map
            .borrow()
            .range(start.to_string()..)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        (entries, DbStatus::Ok)
    }
}

impl LevelDbEnv for MemLevelDbEnv {
    fn open(&self, path: &str, options: &OpenOptions) -> (DbStatus, Option<Box<dyn LevelDb>>) {
        let mut databases = self.databases.borrow_mut();
        if !databases.contains_key(path) {
            if !options.create_if_missing {
                return (DbStatus::Other, None);
            }
            databases.insert(path.to_string(), Rc::new(RefCell::new(BTreeMap::new())));
        }
        if *self.corrupt_on_open.borrow() {
            return (DbStatus::Corruption, None);
        }
        let Some(map) = databases.get(path) else {
            return (DbStatus::Other, None);
        };
        let db = MemDb {
            map: map.clone(),
            fail_writes: *self.fail_writes.borrow(),
        };
        (DbStatus::Ok, Some(Box::new(db)))
    }

    fn destroy(&self, path: &str) -> DbStatus {
        self.databases.borrow_mut().remove(path);
        DbStatus::Ok
    }
}

/// The task runner that a database is deleted on, as
/// `base::SequencedTaskRunner`. Only the two calls that the deleter makes.
pub trait SequencedTaskRunner {
    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `DeleteSoon()`: runs `task` later, on this sequence.
    fn delete_soon(&self, task: Box<dyn FnOnce()>);
}

/// `DataTypeStoreBackend::CustomOnTaskRunnerDeleter`: deletes a database on
/// the sequence of `Init()`. If the current sequence is another one, the
/// deletion is posted there, since destroying the database may block. A
/// deleter without a task runner deletes at once, as the C++ does for a
/// database that was never opened.
pub struct CustomOnTaskRunnerDeleter {
    task_runner: Option<Rc<dyn SequencedTaskRunner>>,
}

impl CustomOnTaskRunnerDeleter {
    /// `CustomOnTaskRunnerDeleter(task_runner)`.
    pub fn new(task_runner: Option<Rc<dyn SequencedTaskRunner>>) -> Self {
        Self { task_runner }
    }

    /// `operator()(ptr)`: deletes `ptr`, or does nothing if it is null.
    pub fn delete<T: ?Sized + 'static>(&self, ptr: Option<Box<T>>) {
        let Some(ptr) = ptr else {
            return;
        };
        match &self.task_runner {
            Some(task_runner) if !task_runner.runs_tasks_in_current_sequence() => {
                task_runner.delete_soon(Box::new(move || drop(ptr)));
            }
            _ => drop(ptr),
        }
    }
}

/// `DataTypeStoreBackend`. It is used on one sequence, from the time `init`
/// is called. The C++ class is reference counted; here the owner holds it.
/// The database is dropped through `db_deleter`, as the C++ `unique_ptr` drops
/// it. Here the backend has no task runner, so the database is dropped at once,
/// on the thread that owns the backend.
pub struct DataTypeStoreBackend {
    env: Box<dyn LevelDbEnv>,
    uma: Box<dyn LevelDbStatusUma>,
    db: Option<Box<dyn LevelDb>>,
    db_deleter: CustomOnTaskRunnerDeleter,
}

impl Drop for DataTypeStoreBackend {
    /// `~DataTypeStoreBackend()`: the database is deleted by `db_deleter`.
    fn drop(&mut self) {
        let db = self.db.take();
        self.db_deleter.delete(db);
    }
}

impl DataTypeStoreBackend {
    /// `CreateInMemoryForTest`: a backend on an in-memory database, already
    /// initialized.
    pub fn create_in_memory_for_test(uma: Box<dyn LevelDbStatusUma>) -> Self {
        let mut backend = Self::new(Box::new(MemLevelDbEnv::new()), uma);
        let error = backend.init("in-memory", &BTreeMap::new());
        debug_assert!(error.is_none());
        backend
    }

    /// `CreateUninitialized`: a backend that opens its databases with
    /// `default_env`, which is `leveldb::Env::Default()` in production. `init`
    /// must be called afterwards.
    pub fn create_uninitialized(
        default_env: Box<dyn LevelDbEnv>,
        uma: Box<dyn LevelDbStatusUma>,
    ) -> Self {
        Self::new(default_env, uma)
    }

    /// `CreateWithCustomEnvForTest`: a backend that uses `env`. `init` must be
    /// called afterwards.
    pub fn create_with_custom_env_for_test(
        env: Box<dyn LevelDbEnv>,
        uma: Box<dyn LevelDbStatusUma>,
    ) -> Self {
        Self::new(env, uma)
    }

    fn new(env: Box<dyn LevelDbEnv>, uma: Box<dyn LevelDbStatusUma>) -> Self {
        Self {
            env,
            uma,
            db: None,
            db_deleter: CustomOnTaskRunnerDeleter::new(None),
        }
    }

    /// `Init`: opens the database at `path`, creating it if needed. If the
    /// database is corrupt it is destroyed and created again. Then it migrates
    /// the schema and applies `prefixes_to_update_or_delete`, in key order: an
    /// `Some(new)` value renames the prefix, `None` deletes its records.
    pub fn init(
        &mut self,
        path: &str,
        prefixes_to_update_or_delete: &BTreeMap<String, Option<String>>,
    ) -> Option<ModelError> {
        debug_assert!(!self.is_initialized());
        let mut status = self.open_database(path);
        if status == DbStatus::Corruption {
            debug_assert!(self.db.is_none());
            status = self.env.destroy(path);
            if status.is_ok() {
                status = self.open_database(path);
            }
        }
        self.log_db_status_by_calling_site_if_needed("Init", &status);
        if !status.is_ok() {
            debug_assert!(self.db.is_none());
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendDbOpenFailed,
            ));
        }
        let current_version = self.get_store_version();
        if current_version == INVALID_SCHEMA_VERSION {
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendInvalidSchemaDescriptor,
            ));
        }
        if current_version != LATEST_SCHEMA_VERSION {
            if let Some(error) = self.migrate(current_version, LATEST_SCHEMA_VERSION) {
                return Some(error);
            }
        }
        for (from, to) in prefixes_to_update_or_delete {
            let error = match to {
                Some(to) => self.update_data_prefix(from, to),
                None => self.remove_data_prefix(from),
            };
            if error.is_some() {
                return error;
            }
        }
        None
    }

    /// `IsInitialized`: whether a database is open.
    pub fn is_initialized(&self) -> bool {
        self.db.is_some()
    }

    /// `ReadRecordsWithPrefix`: reads the records of `id_list` under `prefix`.
    /// A missing record is appended to `missing_id_list`, which is not an error.
    pub fn read_records_with_prefix(
        &self,
        prefix: &str,
        id_list: &IdList,
        record_list: &mut RecordList,
        missing_id_list: &mut IdList,
    ) -> Option<ModelError> {
        let Some(db) = self.db.as_deref() else {
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendDbReadFailed,
            ));
        };
        record_list.reserve(id_list.len());
        for id in id_list {
            let key = format!("{prefix}{id}");
            let result = db.get(&key);
            let status = match &result {
                Ok(_) => DbStatus::Ok,
                Err(status) => status.clone(),
            };
            self.log_db_status_by_calling_site_if_needed("ReadRecords", &status);
            match result {
                Ok(value) => record_list.push(Record {
                    id: id.clone(),
                    data: value,
                }),
                Err(DbStatus::NotFound) => missing_id_list.push(id.clone()),
                Err(_) => {
                    return Some(ModelError::new(
                        from_here!(),
                        ModelErrorType::DataTypeStoreBackendDbReadFailed,
                    ));
                }
            }
        }
        None
    }

    /// `ReadAllRecordsWithPrefix`: all records whose keys start with `prefix`,
    /// with the prefix removed from their ids.
    pub fn read_all_records_with_prefix(
        &self,
        prefix: &str,
        record_list: &mut RecordList,
    ) -> Option<ModelError> {
        let Some(db) = self.db.as_deref() else {
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendDbIterationFailed,
            ));
        };
        let (entries, status) = db.seek(prefix);
        for (key, value) in entries {
            let Some(id) = key.strip_prefix(prefix) else {
                break;
            };
            record_list.push(Record {
                id: id.to_string(),
                data: value,
            });
        }
        self.log_db_status_by_calling_site_if_needed("ReadAllRecords", &status);
        if status.is_ok() {
            None
        } else {
            Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendDbIterationFailed,
            ))
        }
    }

    /// `WriteModifications`: writes `write_batch` to the database.
    pub fn write_modifications(&self, write_batch: &WriteBatch) -> Option<ModelError> {
        let Some(db) = self.db.as_deref() else {
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendWriteModificationsFailed,
            ));
        };
        let status = db.write(write_batch);
        self.log_db_status_by_calling_site_if_needed("WriteModifications", &status);
        if status.is_ok() {
            None
        } else {
            Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendWriteModificationsFailed,
            ))
        }
    }

    /// `DeleteDataAndMetadataForPrefix`: deletes all records under `prefix` in
    /// one batch.
    pub fn delete_data_and_metadata_for_prefix(&self, prefix: &str) -> Option<ModelError> {
        let Some(db) = self.db.as_deref() else {
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendDeletePrefixFailed,
            ));
        };
        let mut write_batch = WriteBatch::default();
        // The C++ does not check the iterator's status here.
        let (entries, _iterator_status) = db.seek(prefix);
        for (key, _) in entries {
            if !key.starts_with(prefix) {
                break;
            }
            write_batch.delete(&key);
        }
        let status = db.write(&write_batch);
        self.log_db_status_by_calling_site_if_needed("DeleteData", &status);
        if status.is_ok() {
            None
        } else {
            Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendDeletePrefixFailed,
            ))
        }
    }

    /// `MigrateForTest`.
    pub fn migrate_for_test(
        &self,
        current_version: i64,
        desired_version: i64,
    ) -> Option<ModelError> {
        self.migrate(current_version, desired_version)
    }

    /// `GetStoreVersionForTest`.
    pub fn get_store_version_for_test(&self) -> i64 {
        self.get_store_version()
    }

    /// `OpenDatabase`: opens the database and keeps it in `db` on success. On
    /// failure `db` is empty and the status tells why.
    fn open_database(&mut self, path: &str) -> DbStatus {
        let options = OpenOptions {
            create_if_missing: true,
            paranoid_checks: true,
            write_buffer_size: 512 * 1024,
        };
        let (status, db) = self.env.open(path, &options);
        let old = std::mem::replace(&mut self.db, db);
        self.db_deleter.delete(old);
        status
    }

    /// `GetStoreVersion`: the schema version, 0 if there is no descriptor, or
    /// -1 if the descriptor cannot be read.
    fn get_store_version(&self) -> i64 {
        let Some(db) = self.db.as_deref() else {
            return INVALID_SCHEMA_VERSION;
        };
        match db.get(DB_SCHEMA_DESCRIPTOR_RECORD_ID) {
            Err(DbStatus::NotFound) => 0,
            Err(status) => {
                self.log_db_status_by_calling_site_if_needed("GetStoreVersion", &status);
                INVALID_SCHEMA_VERSION
            }
            Ok(value) => match DataTypeStoreSchemaDescriptor::decode(&value) {
                Ok(descriptor) => descriptor.version_number(),
                Err(_) => INVALID_SCHEMA_VERSION,
            },
        }
    }

    /// `Migrate`: moves the schema from `current_version` to `desired_version`.
    fn migrate(&self, mut current_version: i64, desired_version: i64) -> Option<ModelError> {
        if current_version == 0 && self.migrate_0_to_1() {
            current_version = 1;
        }
        if current_version == desired_version {
            None
        } else if current_version > desired_version {
            Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendSchemaVersionTooHigh,
            ))
        } else {
            Some(ModelError::new(
                from_here!(),
                ModelErrorType::DataTypeStoreBackendSchemaUpgradeFailed,
            ))
        }
    }

    /// `Migrate0To1`: writes the schema descriptor with version 1.
    fn migrate_0_to_1(&self) -> bool {
        let Some(db) = self.db.as_deref() else {
            return false;
        };
        let descriptor = DataTypeStoreSchemaDescriptor {
            version_number: Some(1),
            ..Default::default()
        };
        db.put(DB_SCHEMA_DESCRIPTOR_RECORD_ID, &descriptor.encode())
            .is_ok()
    }

    /// `UpdateDataPrefix`: renames every key under `old_prefix` to `new_prefix`.
    fn update_data_prefix(&self, old_prefix: &str, new_prefix: &str) -> Option<ModelError> {
        let mut records = RecordList::new();
        if let Some(error) = self.read_all_records_with_prefix(old_prefix, &mut records) {
            return Some(error);
        }
        let mut write_batch = WriteBatch::default();
        for record in &records {
            write_batch.delete(&format!("{old_prefix}{}", record.id));
            write_batch.put(&format!("{new_prefix}{}", record.id), &record.data);
        }
        self.write_modifications(&write_batch)
    }

    /// `RemoveDataPrefix`: deletes every record under `prefix`.
    fn remove_data_prefix(&self, prefix: &str) -> Option<ModelError> {
        let mut records = RecordList::new();
        if let Some(error) = self.read_all_records_with_prefix(prefix, &mut records) {
            return Some(error);
        }
        let mut write_batch = WriteBatch::default();
        for record in &records {
            write_batch.delete(&format!("{prefix}{}", record.id));
        }
        self.write_modifications(&write_batch)
    }

    /// `LogDbStatusByCallingSiteIfNeeded`: records the status of a failed
    /// operation in the histograms of `calling_site`.
    fn log_db_status_by_calling_site_if_needed(&self, calling_site: &str, status: &DbStatus) {
        if status.is_ok() {
            return;
        }
        let histogram_name = format!("Sync.DataTypeStoreBackendError.{calling_site}");
        let sample = self.uma.status_uma_value(status);
        debug_assert!(sample <= self.uma.status_uma_max());
        UMA_HISTOGRAMS.with(|histograms| histograms.record(&histogram_name, sample));
        if matches!(status, DbStatus::IoError { .. }) {
            if let Some(file_error_sample) = self.uma.io_error_sample(status) {
                UMA_HISTOGRAMS.with(|histograms| {
                    histograms.record(&format!("{histogram_name}.IOError"), file_error_sample)
                });
            }
        }
    }
}

/// `kLatestSchemaVersion`.
pub const LATEST_SCHEMA_VERSION: i64 = 1;

/// `kDBSchemaDescriptorRecordId`.
pub const DB_SCHEMA_DESCRIPTOR_RECORD_ID: &str = "_mts_schema_descriptor";

#[cfg(test)]
mod tests {
    use super::*;

    /// The status mapping of the tests: the sample of an I/O error is the
    /// negated `base::File::Error`, as the C++ records it.
    struct TestUma;

    impl LevelDbStatusUma for TestUma {
        fn status_uma_value(&self, status: &DbStatus) -> i64 {
            match status {
                DbStatus::Ok => 0,
                DbStatus::NotFound => 1,
                DbStatus::Corruption => 2,
                DbStatus::IoError { .. } => 3,
                DbStatus::Other => 4,
            }
        }

        fn status_uma_max(&self) -> i64 {
            4
        }

        fn io_error_sample(&self, status: &DbStatus) -> Option<i64> {
            match status {
                DbStatus::IoError {
                    file_error: Some(file_error),
                } => Some(-i64::from(*file_error)),
                _ => None,
            }
        }
    }

    /// `base::File::FILE_ERROR_ACCESS_DENIED`, from `base/files/file.h`.
    const FILE_ERROR_ACCESS_DENIED: i32 = -5;

    fn uma() -> Box<dyn LevelDbStatusUma> {
        Box::new(TestUma)
    }

    /// An environment that is shared by the backends of one test, as the files
    /// of one directory are shared in the C++ tests.
    struct SharedEnv(Rc<MemLevelDbEnv>);

    impl LevelDbEnv for SharedEnv {
        fn open(&self, path: &str, options: &OpenOptions) -> (DbStatus, Option<Box<dyn LevelDb>>) {
            self.0.open(path, options)
        }

        fn destroy(&self, path: &str) -> DbStatus {
            self.0.destroy(path)
        }
    }

    fn shared(env: &Rc<MemLevelDbEnv>) -> Box<dyn LevelDbEnv> {
        Box::new(SharedEnv(Rc::clone(env)))
    }

    /// `CreateUninitialized()` on the shared environment.
    fn uninitialized(env: &Rc<MemLevelDbEnv>) -> DataTypeStoreBackend {
        DataTypeStoreBackend::create_uninitialized(shared(env), uma())
    }

    /// `ReadAllRecordsWithPrefix()`, with the records sorted by id.
    fn read_all(backend: &DataTypeStoreBackend, prefix: &str) -> Vec<(String, Vec<u8>)> {
        let mut record_list = RecordList::new();
        assert!(backend
            .read_all_records_with_prefix(prefix, &mut record_list)
            .is_none());
        let mut records: Vec<(String, Vec<u8>)> = record_list
            .into_iter()
            .map(|record| (record.id, record.data))
            .collect();
        records.sort();
        records
    }

    /// The expected records, sorted, as `UnorderedElementsAre` compares them.
    fn expected(records: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
        let mut expected: Vec<(String, Vec<u8>)> = records
            .iter()
            .map(|(id, data)| (id.to_string(), data.as_bytes().to_vec()))
            .collect();
        expected.sort();
        expected
    }

    /// Writes `puts` in one batch.
    fn write_puts(backend: &DataTypeStoreBackend, puts: &[(&str, &str)]) {
        let mut write_batch = WriteBatch::default();
        for (key, value) in puts {
            write_batch.put(key, value.as_bytes());
        }
        assert!(backend.write_modifications(&write_batch).is_none());
    }

    /// The samples recorded for `name` since the first `before` of them.
    fn samples_since(name: &str, before: usize) -> Vec<i64> {
        uma_histograms().samples(name).split_off(before)
    }

    /// Puts the reading list data of the local store, and optionally the data of
    /// other types, into the store, as the migration tests set it up.
    fn put_reading_list_setup(env: &Rc<MemLevelDbEnv>, with_other_types: bool) {
        let mut backend = uninitialized(env);
        assert!(backend.init("path", &BTreeMap::new()).is_none());
        let mut puts = vec![
            ("reading_list-dt-id1", "rl_data1"),
            ("reading_list-md-id1", "rl_metadata1"),
            ("reading_list-GlobalMetadata", "rl_global_metadata"),
        ];
        if with_other_types {
            puts.extend([
                ("bookmarks-dt-id1", "bm_data1"),
                ("bookmarks-md-id1", "bm_metadata1"),
                ("bookmarks-GlobalMetadata", "bm_global_metadata"),
                ("A-passwords-dt-id1", "pw_data1"),
                ("A-passwords-md-id1", "pw_metadata1"),
                ("A-passwords-GlobalMetadata", "pw_global_metadata"),
            ]);
        }
        write_puts(&backend, &puts);
        drop(backend);
    }

    #[test]
    fn write_then_read() {
        let env = Rc::new(MemLevelDbEnv::new());
        let mut backend = uninitialized(&env);
        assert!(backend.init("temp", &BTreeMap::new()).is_none());

        write_puts(&backend, &[("prefix:id1", "data1")]);
        assert_eq!(
            vec![("id1".to_string(), b"data1".to_vec())],
            read_all(&backend, "prefix:")
        );

        // Recreate the backend in the same environment and read the record.
        drop(backend);
        let mut backend = uninitialized(&env);
        assert!(backend.init("temp", &BTreeMap::new()).is_none());
        assert_eq!(
            vec![("id1".to_string(), b"data1".to_vec())],
            read_all(&backend, "prefix:")
        );
    }

    #[test]
    fn read_all_records_with_prefix() {
        let backend = DataTypeStoreBackend::create_in_memory_for_test(uma());
        write_puts(
            &backend,
            &[("prefix1:id1", "data1"), ("prefix2:id2", "data2")],
        );
        assert_eq!(
            vec![("id1".to_string(), b"data1".to_vec())],
            read_all(&backend, "prefix1:")
        );
    }

    #[test]
    fn read_deleted_record() {
        let backend = DataTypeStoreBackend::create_in_memory_for_test(uma());
        write_puts(
            &backend,
            &[("prefix:id1", "data1"), ("prefix:id2", "data2")],
        );

        let id_list: IdList = vec!["id1".to_string(), "id2".to_string()];
        let mut record_list = RecordList::new();
        let mut missing_id_list = IdList::new();
        assert!(backend
            .read_records_with_prefix("prefix:", &id_list, &mut record_list, &mut missing_id_list)
            .is_none());
        assert_eq!(2, record_list.len());
        assert!(missing_id_list.is_empty());

        // Delete one record.
        let mut write_batch = WriteBatch::default();
        write_batch.delete("prefix:id2");
        assert!(backend.write_modifications(&write_batch).is_none());

        // The deleted record id is returned in missing_id_list.
        record_list.clear();
        missing_id_list.clear();
        assert!(backend
            .read_records_with_prefix("prefix:", &id_list, &mut record_list, &mut missing_id_list)
            .is_none());
        assert_eq!(1, record_list.len());
        assert_eq!("id1", record_list[0].id);
        assert_eq!(vec!["id2".to_string()], missing_id_list);
    }

    #[test]
    fn delete_data_and_metadata_for_prefix() {
        let backend = DataTypeStoreBackend::create_in_memory_for_test(uma());
        write_puts(
            &backend,
            &[
                ("prefix1:id1", "data1"),
                ("prefix2:id2", "data2"),
                ("prefix2:id3", "data3"),
                ("prefix3:id4", "data4"),
            ],
        );
        assert!(backend
            .delete_data_and_metadata_for_prefix("prefix2:")
            .is_none());
        assert!(read_all(&backend, "prefix2:").is_empty());
        assert_eq!(1, read_all(&backend, "prefix1:").len());
        assert_eq!(1, read_all(&backend, "prefix3:").len());
    }

    #[test]
    fn migrate_no_schema_version_to_latest_version() {
        let backend = DataTypeStoreBackend::create_in_memory_for_test(uma());
        assert_eq!(LATEST_SCHEMA_VERSION, backend.get_store_version_for_test());
    }

    #[test]
    fn migrate0_to1() {
        let backend = DataTypeStoreBackend::create_in_memory_for_test(uma());
        let mut write_batch = WriteBatch::default();
        write_batch.delete(DB_SCHEMA_DESCRIPTOR_RECORD_ID);
        assert!(backend.write_modifications(&write_batch).is_none());
        assert_eq!(0, backend.get_store_version_for_test());

        assert!(backend.migrate_for_test(0, 1).is_none());
        assert_eq!(1, backend.get_store_version_for_test());
    }

    #[test]
    fn migrate_with_higher_existing_version_fails() {
        let backend = DataTypeStoreBackend::create_in_memory_for_test(uma());
        let error = backend
            .migrate_for_test(LATEST_SCHEMA_VERSION + 1, LATEST_SCHEMA_VERSION)
            .expect("a higher schema version must fail");
        assert_eq!(
            ModelErrorType::DataTypeStoreBackendSchemaVersionTooHigh,
            error.type_()
        );
    }

    #[test]
    fn migrate_reading_list_from_local_to_account() {
        let env = Rc::new(MemLevelDbEnv::new());
        // Setup: the persisted data of the local store and of the account store.
        put_reading_list_setup(&env, true);

        // Recreate the backend and trigger the ReadingList migration.
        let mut backend = uninitialized(&env);
        assert!(backend
            .init(
                "path",
                &BTreeMap::from([(
                    "reading_list".to_string(),
                    Some("A-reading_list".to_string())
                )])
            )
            .is_none());

        // Local ReadingList data should be empty now.
        assert!(read_all(&backend, "reading_list-").is_empty());
        // Instead, the existing ReadingList data should be in the account store.
        assert_eq!(
            expected(&[
                ("dt-id1", "rl_data1"),
                ("md-id1", "rl_metadata1"),
                ("GlobalMetadata", "rl_global_metadata"),
            ]),
            read_all(&backend, "A-reading_list-")
        );
        // Data from other types should be unaffected.
        assert_eq!(
            expected(&[
                ("dt-id1", "bm_data1"),
                ("md-id1", "bm_metadata1"),
                ("GlobalMetadata", "bm_global_metadata"),
            ]),
            read_all(&backend, "bookmarks-")
        );
        assert_eq!(
            expected(&[
                ("dt-id1", "pw_data1"),
                ("md-id1", "pw_metadata1"),
                ("GlobalMetadata", "pw_global_metadata"),
            ]),
            read_all(&backend, "A-passwords-")
        );
    }

    #[test]
    fn migrate_reading_list_from_local_to_account_idempotent() {
        let env = Rc::new(MemLevelDbEnv::new());
        put_reading_list_setup(&env, false);
        let migration = BTreeMap::from([(
            "reading_list".to_string(),
            Some("A-reading_list".to_string()),
        )]);

        // The migration runs for the first time.
        let mut backend = uninitialized(&env);
        assert!(backend.init("path", &migration).is_none());
        drop(backend);

        // The migration runs again. It has no further effect.
        let mut backend = uninitialized(&env);
        assert!(backend.init("path", &migration).is_none());

        assert!(read_all(&backend, "reading_list-").is_empty());
        assert_eq!(
            expected(&[
                ("dt-id1", "rl_data1"),
                ("md-id1", "rl_metadata1"),
                ("GlobalMetadata", "rl_global_metadata"),
            ]),
            read_all(&backend, "A-reading_list-")
        );
    }

    #[test]
    fn prefixes_to_delete() {
        let env = Rc::new(MemLevelDbEnv::new());
        // Setup: put some data into the persisted storage.
        {
            let mut backend = uninitialized(&env);
            assert!(backend.init("path", &BTreeMap::new()).is_none());
            write_puts(
                &backend,
                &[
                    ("deleted-prefix-deleted-suffix", "deleted-value"),
                    ("kept-prefix-kept-suffix", "kept-value"),
                ],
            );
            drop(backend);
        }

        // Recreate the backend and trigger the migration.
        let mut backend = uninitialized(&env);
        assert!(backend
            .init(
                "path",
                &BTreeMap::from([("deleted-prefix-".to_string(), None)])
            )
            .is_none());
        assert!(read_all(&backend, "deleted-prefix-").is_empty());
        assert_eq!(
            expected(&[("kept-suffix", "kept-value")]),
            read_all(&backend, "kept-prefix-")
        );
    }

    #[test]
    fn recover_after_corruption() {
        /// An environment whose first open of the database finds it corrupt.
        struct CorruptOnceEnv {
            inner: Rc<MemLevelDbEnv>,
            corrupt_next_open: std::cell::Cell<bool>,
        }

        impl LevelDbEnv for CorruptOnceEnv {
            fn open(
                &self,
                path: &str,
                options: &OpenOptions,
            ) -> (DbStatus, Option<Box<dyn LevelDb>>) {
                if self.corrupt_next_open.replace(false) {
                    return (DbStatus::Corruption, None);
                }
                self.inner.open(path, options)
            }

            fn destroy(&self, path: &str) -> DbStatus {
                self.inner.destroy(path)
            }
        }

        let env = CorruptOnceEnv {
            inner: Rc::new(MemLevelDbEnv::new()),
            corrupt_next_open: std::cell::Cell::new(true),
        };
        let mut backend = DataTypeStoreBackend::create_uninitialized(Box::new(env), uma());
        assert!(backend.init("path", &BTreeMap::new()).is_none());
        assert!(backend.is_initialized());
        assert_eq!(LATEST_SCHEMA_VERSION, backend.get_store_version_for_test());
    }

    #[test]
    fn report_io_error() {
        /// An environment whose databases cannot be locked, as the injected
        /// error environment of the C++ test.
        struct InjectedErrorEnv;

        impl LevelDbEnv for InjectedErrorEnv {
            fn open(
                &self,
                _path: &str,
                _options: &OpenOptions,
            ) -> (DbStatus, Option<Box<dyn LevelDb>>) {
                (
                    DbStatus::IoError {
                        file_error: Some(FILE_ERROR_ACCESS_DENIED),
                    },
                    None,
                )
            }

            fn destroy(&self, _path: &str) -> DbStatus {
                DbStatus::Ok
            }
        }

        let before = uma_histograms().total("Sync.DataTypeStoreBackendError.Init.IOError");
        let mut backend = DataTypeStoreBackend::create_with_custom_env_for_test(
            Box::new(InjectedErrorEnv),
            uma(),
        );
        assert!(backend.init("path", &BTreeMap::new()).is_some());

        // base::File::Error codes are negative, but are recorded as positive
        // values in the UMA histogram.
        assert_eq!(
            vec![-i64::from(FILE_ERROR_ACCESS_DENIED)],
            samples_since("Sync.DataTypeStoreBackendError.Init.IOError", before)
        );
    }
}
