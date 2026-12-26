// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/proto_leveldb_wrapper.{h,cc}`.
//!
//! Each operation runs its blocking work on the task queue that the wrapper
//! was given, and then calls the callback. The C++ posts the reply to the
//! sequence that made the call. Here the work and the reply both run on the
//! one [`TaskQueue`], which is the only sequence the port has. The replies stay
//! in the order of the calls.
//!
//! A call on a wrapper that has no database yet does not reach a database. Its
//! callback gets the same failure result as a database that is not open. The C++
//! code dereferences the null pointer there.

use std::path::Path;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_history_s1::proto_database::{
    create_simple_options, DestroyCallback, GetCallback, InitCallback, InitStatus,
    InitStatusCallback, KeyFilter, KeyIteratorController, LoadCallback as LoadEntriesCallback,
    LoadKeysAndEntriesCallback, LoadKeysCallback, UpdateCallback,
};

use crate::leveldb::{DbEnv, Options, ReadOptions, Status};
use crate::leveldb_database::{
    KeyValueMap, KeyValueVector, KeyVector, LevelDb, SharedLevelDb, ValueVector,
};

/// `Enums::InitStatus` for the status of an open.
fn init_status_from(status: &Status) -> InitStatus {
    if status.is_ok() {
        InitStatus::Ok
    } else if status.is_corruption() {
        InitStatus::Corrupt
    } else if status.is_not_supported_error() || status.is_invalid_argument() {
        InitStatus::InvalidOperation
    } else {
        InitStatus::Error
    }
}

/// `ProtoLevelDBWrapper`.
pub struct ProtoLevelDbWrapper {
    task_runner: TaskQueue,
    db: Option<SharedLevelDb>,
}

impl ProtoLevelDbWrapper {
    /// `ProtoLevelDBWrapper(task_runner)`. The database is set by
    /// [`ProtoLevelDbWrapper::init_with_database`].
    pub fn new(task_runner: TaskQueue) -> Self {
        Self {
            task_runner,
            db: None,
        }
    }

    /// `ProtoLevelDBWrapper(task_runner, db)`.
    pub fn with_database(task_runner: TaskQueue, db: SharedLevelDb) -> Self {
        Self {
            task_runner,
            db: Some(db),
        }
    }

    /// `ProtoLevelDBWrapper::task_runner()`.
    pub fn task_runner(&self) -> &TaskQueue {
        &self.task_runner
    }

    /// Runs `work` on the task queue, then `reply` with its result. The reply
    /// is posted from the work, so it runs after every task that was already
    /// queued. This is `PostTaskAndReplyWithResult`.
    fn post_and_reply<T: 'static>(
        &self,
        work: impl FnOnce() -> T + 'static,
        reply: impl FnOnce(T) + 'static,
    ) {
        let queue = self.task_runner.clone();
        self.task_runner.post(move || {
            let value = work();
            queue.post(move || reply(value));
        });
    }

    /// `ProtoLevelDBWrapper::Destroy(db_dir, task_runner, callback)`: destroys
    /// the database in `db_dir` without a wrapper. The options are
    /// `CreateSimpleOptions()`, for the default environment `env`.
    pub fn destroy_directory(
        db_dir: &Path,
        task_runner: &TaskQueue,
        env: Rc<dyn DbEnv>,
        callback: DestroyCallback,
    ) {
        let dir = db_dir.to_path_buf();
        let options = Options::from(create_simple_options(false));
        let queue = task_runner.clone();
        task_runner.post(move || {
            let result = env.destroy(&dir, &options).is_ok();
            queue.post(move || callback(result));
        });
    }

    /// `ProtoLevelDBWrapper::RunInitCallback`.
    pub fn run_init_callback(callback: InitCallback, status: &Status) {
        callback(status.is_ok());
    }

    /// `ProtoLevelDBWrapper::InitWithDatabase`. Opens `database` on the task
    /// queue, and sets it as the database of this wrapper.
    pub fn init_with_database(
        &mut self,
        database: SharedLevelDb,
        database_dir: &Path,
        options: &Options,
        destroy_on_corruption: bool,
        callback: InitStatusCallback,
    ) {
        self.db = Some(database.clone());
        let dir = database_dir.to_path_buf();
        let options = options.clone();
        self.post_and_reply(
            move || {
                let status = database.borrow_mut().init_with_destroy_on_corruption(
                    &dir,
                    &options,
                    destroy_on_corruption,
                );
                init_status_from(&status)
            },
            callback,
        );
    }

    /// `UpdateEntries`.
    pub fn update_entries(
        &self,
        entries_to_save: KeyValueVector,
        keys_to_remove: KeyVector,
        callback: UpdateCallback,
    ) {
        let db = self.db.clone();
        self.post_and_reply(
            move || match db {
                Some(db) => {
                    let mut status = Status::default();
                    db.borrow_mut()
                        .save(&entries_to_save, &keys_to_remove, &mut status)
                }
                None => false,
            },
            callback,
        );
    }

    /// `UpdateEntriesWithRemoveFilter` without a target prefix.
    pub fn update_entries_with_remove_filter(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: Option<KeyFilter>,
        callback: UpdateCallback,
    ) {
        self.update_entries_with_remove_filter_and_prefix(
            entries_to_save,
            delete_key_filter,
            &[],
            callback,
        );
    }

    /// `UpdateEntriesWithRemoveFilter` with a target prefix.
    pub fn update_entries_with_remove_filter_and_prefix(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: Option<KeyFilter>,
        target_prefix: &[u8],
        callback: UpdateCallback,
    ) {
        let db = self.db.clone();
        let prefix = target_prefix.to_vec();
        self.post_and_reply(
            move || match db {
                Some(db) => {
                    let mut status = Status::default();
                    db.borrow_mut().update_with_remove_filter_and_prefix(
                        &entries_to_save,
                        delete_key_filter.as_ref(),
                        &prefix,
                        &mut status,
                    )
                }
                None => false,
            },
            callback,
        );
    }

    /// `LoadEntries`: loads every value.
    pub fn load_entries(&self, callback: LoadEntriesCallback) {
        self.load_entries_with_filter(None, callback);
    }

    /// `LoadEntriesWithFilter` with default read options and no prefix.
    pub fn load_entries_with_filter(
        &self,
        key_filter: Option<KeyFilter>,
        callback: LoadEntriesCallback,
    ) {
        self.load_entries_with_filter_and_options(
            key_filter,
            ReadOptions::default(),
            &[],
            callback,
        );
    }

    /// `LoadEntriesWithFilter` with read options and a prefix.
    pub fn load_entries_with_filter_and_options(
        &self,
        key_filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadEntriesCallback,
    ) {
        let db = self.db.clone();
        let prefix = target_prefix.to_vec();
        self.post_and_reply(
            move || {
                let mut entries = ValueVector::new();
                let success = match db {
                    Some(db) => db.borrow_mut().load_with_filter_and_options(
                        key_filter.as_ref(),
                        &mut entries,
                        options,
                        &prefix,
                    ),
                    None => false,
                };
                (success, entries)
            },
            move |(success, entries)| callback(success, Some(entries)),
        );
    }

    /// `LoadKeysAndEntries`: loads every key and value.
    pub fn load_keys_and_entries(&self, callback: LoadKeysAndEntriesCallback) {
        self.load_keys_and_entries_with_filter(None, callback);
    }

    /// `LoadKeysAndEntriesWithFilter` with default read options and no prefix.
    pub fn load_keys_and_entries_with_filter(
        &self,
        key_filter: Option<KeyFilter>,
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.load_keys_and_entries_with_filter_and_options(
            key_filter,
            ReadOptions::default(),
            &[],
            callback,
        );
    }

    /// `LoadKeysAndEntriesWithFilter` with read options and a prefix.
    pub fn load_keys_and_entries_with_filter_and_options(
        &self,
        key_filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        let prefix = target_prefix.to_vec();
        let prefix_stop: KeyFilter = Rc::new(move |key: &[u8]| key.starts_with(&prefix));
        self.load_keys_and_entries_while_filtered(
            Some(prefix_stop),
            key_filter,
            options,
            target_prefix,
            callback,
        );
    }

    /// `LoadKeysAndEntriesInRange`: the keys from `start` up to and including
    /// `end`.
    pub fn load_keys_and_entries_in_range(
        &self,
        start: &[u8],
        end: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        let end = end.to_vec();
        let range_end: KeyFilter = Rc::new(move |key: &[u8]| key <= end.as_slice());
        self.load_keys_and_entries_while_filtered(
            Some(range_end),
            None,
            ReadOptions::default(),
            start,
            callback,
        );
    }

    /// `LoadKeysAndEntriesWhile(controller, options, start_key, callback)`.
    pub fn load_keys_and_entries_while_controller(
        &self,
        controller: KeyIteratorController,
        options: ReadOptions,
        start_key: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        let db = self.db.clone();
        let start = start_key.to_vec();
        self.post_and_reply(
            move || {
                let mut keys_entries = KeyValueMap::new();
                let success = match db {
                    Some(db) => db.borrow_mut().load_keys_and_entries_while(
                        &mut keys_entries,
                        options,
                        &start,
                        &controller,
                    ),
                    None => false,
                };
                (success, keys_entries)
            },
            move |(success, keys_entries)| callback(success, Some(keys_entries)),
        );
    }

    /// `LoadKeysAndEntriesWhile(while_callback, filter, options, start_key,
    /// callback)`. The controller is `ComputeIteratorAction` of the two
    /// filters.
    pub fn load_keys_and_entries_while_filtered(
        &self,
        while_callback: Option<KeyFilter>,
        filter: Option<KeyFilter>,
        options: ReadOptions,
        start_key: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        let controller: KeyIteratorController = Rc::new(move |key: &[u8]| {
            LevelDb::compute_iterator_action(while_callback.as_ref(), filter.as_ref(), key)
        });
        self.load_keys_and_entries_while_controller(controller, options, start_key, callback);
    }

    /// `LoadKeysAndEntriesWhile(start_key, controller, callback)` with default
    /// read options.
    pub fn load_keys_and_entries_while_from(
        &self,
        start_key: &[u8],
        controller: KeyIteratorController,
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.load_keys_and_entries_while_controller(
            controller,
            ReadOptions::default(),
            start_key,
            callback,
        );
    }

    /// `LoadKeys`: loads every key.
    pub fn load_keys(&self, callback: LoadKeysCallback) {
        self.load_keys_with_prefix(&[], callback);
    }

    /// `LoadKeys` with a target prefix.
    pub fn load_keys_with_prefix(&self, target_prefix: &[u8], callback: LoadKeysCallback) {
        let db = self.db.clone();
        let prefix = target_prefix.to_vec();
        self.post_and_reply(
            move || {
                let mut keys = KeyVector::new();
                let success = match db {
                    Some(db) => db.borrow_mut().load_keys_with_prefix(&prefix, &mut keys),
                    None => false,
                };
                (success, keys)
            },
            move |(success, keys)| callback(success, Some(keys)),
        );
    }

    /// `GetEntry`. The callback gets the value, or nothing when the key is
    /// missing.
    pub fn get_entry(&self, key: &[u8], callback: GetCallback) {
        let db = self.db.clone();
        let key = key.to_vec();
        self.post_and_reply(
            move || {
                let mut found = false;
                let mut entry = Vec::new();
                let mut status = Status::default();
                let success = match db {
                    Some(db) => db
                        .borrow_mut()
                        .get(&key, &mut found, &mut entry, &mut status),
                    None => false,
                };
                (success, found, entry)
            },
            move |(success, found, entry)| callback(success, found.then_some(entry)),
        );
    }

    /// `RemoveKeys`: deletes the keys that match `filter` under `target_prefix`.
    pub fn remove_keys(
        &self,
        filter: Option<KeyFilter>,
        target_prefix: &[u8],
        callback: UpdateCallback,
    ) {
        self.update_entries_with_remove_filter_and_prefix(
            KeyValueVector::new(),
            filter,
            target_prefix,
            callback,
        );
    }

    /// `Destroy(callback)`: closes and deletes the database.
    pub fn destroy(&self, callback: DestroyCallback) {
        let db = self.db.clone();
        self.post_and_reply(
            move || match db {
                Some(db) => db.borrow_mut().destroy().is_ok(),
                None => false,
            },
            callback,
        );
    }
}
