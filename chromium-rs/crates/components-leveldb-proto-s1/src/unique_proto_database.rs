// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/unique_proto_database.{h,cc}`.
//!
//! `UniqueProtoDatabase` owns one LevelDB and forwards each call to its
//! [`ProtoLevelDbWrapper`]. The values are byte strings. The C++ class is the
//! `ProtoDatabase<std::string>` implementation, and the protocol buffer layer
//! on top of it is not in this crate.
//!
//! The C++ constructors take the task runner, and the LevelDB environment is
//! global. Here the caller gives a [`DbContext`] with the environment and the
//! feature state.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_history_s1::proto_database::{
    DestroyCallback, GetCallback, InitStatusCallback, KeyFilter, KeyIteratorController,
    LoadCallback as LoadEntriesCallback, LoadKeysAndEntriesCallback, LoadKeysCallback,
    UpdateCallback,
};

use crate::leveldb::{Options, ReadOptions};
use crate::leveldb_database::{DbContext, KeyValueVector, KeyVector, LevelDb, SharedLevelDb};
use crate::proto_leveldb_wrapper::ProtoLevelDbWrapper;

/// `UniqueProtoDatabase`.
pub struct UniqueProtoDatabase {
    db_wrapper: ProtoLevelDbWrapper,
    context: DbContext,
    database_dir: PathBuf,
    options: Options,
    /// The database that `init` created. A database given to
    /// `init_with_database` is not owned here.
    db: Option<SharedLevelDb>,
}

impl UniqueProtoDatabase {
    /// `UniqueProtoDatabase(task_runner)`.
    pub fn new(task_runner: TaskQueue, context: DbContext) -> Self {
        Self {
            db_wrapper: ProtoLevelDbWrapper::new(task_runner),
            context,
            database_dir: PathBuf::new(),
            options: Options::default(),
            db: None,
        }
    }

    /// `UniqueProtoDatabase(std::unique_ptr<ProtoLevelDBWrapper>)`.
    pub fn with_wrapper(db_wrapper: ProtoLevelDbWrapper, context: DbContext) -> Self {
        Self {
            db_wrapper,
            context,
            database_dir: PathBuf::new(),
            options: Options::default(),
            db: None,
        }
    }

    /// `UniqueProtoDatabase(database_dir, options, task_runner)`.
    pub fn with_directory(
        database_dir: PathBuf,
        options: Options,
        task_runner: TaskQueue,
        context: DbContext,
    ) -> Self {
        let mut db = Self::new(task_runner, context);
        db.database_dir = database_dir;
        db.options = options;
        db
    }

    /// `Init(client_name, callback)`. Creates a LevelDB for the directory and
    /// options that were given at construction.
    pub fn init(&mut self, client_name: &str, callback: InitStatusCallback) {
        let db: SharedLevelDb = Rc::new(RefCell::new(LevelDb::new(
            client_name,
            self.context.clone(),
        )));
        self.db = Some(db.clone());
        let dir = self.database_dir.clone();
        let options = self.options.clone();
        self.init_with_database(db, &dir, &options, true, callback);
    }

    /// `InitWithDatabase(database, database_dir, options, destroy_on_corruption,
    /// callback)`. As in C++, the `destroy_on_corruption` argument is ignored:
    /// the database is always opened with `destroy_on_corruption` set to true,
    /// to keep the original behaviour in which a corrupt database is destroyed.
    pub fn init_with_database(
        &mut self,
        database: SharedLevelDb,
        database_dir: &std::path::Path,
        options: &Options,
        _destroy_on_corruption: bool,
        callback: InitStatusCallback,
    ) {
        self.db_wrapper
            .init_with_database(database, database_dir, options, true, callback);
    }

    /// `UpdateEntries`.
    pub fn update_entries(
        &self,
        entries_to_save: KeyValueVector,
        keys_to_remove: KeyVector,
        callback: UpdateCallback,
    ) {
        self.db_wrapper
            .update_entries(entries_to_save, keys_to_remove, callback);
    }

    /// `UpdateEntriesWithRemoveFilter` without a target prefix.
    pub fn update_entries_with_remove_filter(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: Option<KeyFilter>,
        callback: UpdateCallback,
    ) {
        self.db_wrapper.update_entries_with_remove_filter(
            entries_to_save,
            delete_key_filter,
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
        self.db_wrapper
            .update_entries_with_remove_filter_and_prefix(
                entries_to_save,
                delete_key_filter,
                target_prefix,
                callback,
            );
    }

    /// `LoadEntries`.
    pub fn load_entries(&self, callback: LoadEntriesCallback) {
        self.db_wrapper.load_entries(callback);
    }

    /// `LoadEntriesWithFilter`.
    pub fn load_entries_with_filter(
        &self,
        filter: Option<KeyFilter>,
        callback: LoadEntriesCallback,
    ) {
        self.db_wrapper.load_entries_with_filter(filter, callback);
    }

    /// `LoadEntriesWithFilter` with read options and a prefix.
    pub fn load_entries_with_filter_and_options(
        &self,
        key_filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadEntriesCallback,
    ) {
        self.db_wrapper.load_entries_with_filter_and_options(
            key_filter,
            options,
            target_prefix,
            callback,
        );
    }

    /// `LoadKeysAndEntries`.
    pub fn load_keys_and_entries(&self, callback: LoadKeysAndEntriesCallback) {
        self.db_wrapper.load_keys_and_entries(callback);
    }

    /// `LoadKeysAndEntriesWithFilter`.
    pub fn load_keys_and_entries_with_filter(
        &self,
        filter: Option<KeyFilter>,
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.db_wrapper
            .load_keys_and_entries_with_filter(filter, callback);
    }

    /// `LoadKeysAndEntriesWithFilter` with read options and a prefix.
    pub fn load_keys_and_entries_with_filter_and_options(
        &self,
        filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.db_wrapper
            .load_keys_and_entries_with_filter_and_options(
                filter,
                options,
                target_prefix,
                callback,
            );
    }

    /// `LoadKeysAndEntriesInRange`.
    pub fn load_keys_and_entries_in_range(
        &self,
        start: &[u8],
        end: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.db_wrapper
            .load_keys_and_entries_in_range(start, end, callback);
    }

    /// `LoadKeysAndEntriesWhile(start, controller, callback)`.
    pub fn load_keys_and_entries_while(
        &self,
        start: &[u8],
        controller: KeyIteratorController,
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.db_wrapper
            .load_keys_and_entries_while_from(start, controller, callback);
    }

    /// `LoadKeys`.
    pub fn load_keys(&self, callback: LoadKeysCallback) {
        self.db_wrapper.load_keys(callback);
    }

    /// `LoadKeys` with a target prefix.
    pub fn load_keys_with_prefix(&self, target_prefix: &[u8], callback: LoadKeysCallback) {
        self.db_wrapper
            .load_keys_with_prefix(target_prefix, callback);
    }

    /// `GetEntry`.
    pub fn get_entry(&self, key: &[u8], callback: GetCallback) {
        self.db_wrapper.get_entry(key, callback);
    }

    /// `Destroy`.
    pub fn destroy(&self, callback: DestroyCallback) {
        self.db_wrapper.destroy(callback);
    }

    /// `RemoveKeysForTesting`.
    pub fn remove_keys_for_testing(
        &self,
        key_filter: Option<KeyFilter>,
        target_prefix: &[u8],
        callback: UpdateCallback,
    ) {
        self.db_wrapper
            .remove_keys(key_filter, target_prefix, callback);
    }

    /// The task queue of the wrapper. `MigrationDelegate` posts to it.
    pub fn task_runner(&self) -> &TaskQueue {
        self.db_wrapper.task_runner()
    }
}

impl Drop for UniqueProtoDatabase {
    /// `~UniqueProtoDatabase`: the LevelDB is deleted on the task queue, after
    /// the work that is already queued. The queue accepts every task, so the
    /// C++ warning when `DeleteSoon` fails cannot happen here.
    fn drop(&mut self) {
        if let Some(db) = self.db.take() {
            self.db_wrapper.task_runner().post(move || drop(db));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leveldb::{MemoryEnv, Status};
    use crate::leveldb_database::{KeyValueMap, LevelDbApi, ValueVector};
    use chromium_base::feature::FeatureList;
    use components_history_s1::proto_database::{create_simple_options, InitStatus};
    use std::collections::BTreeMap;
    use std::path::Path;

    /// The C++ `TestProto` is stored as the bytes `id=data`. Tests compare the
    /// bytes, which is what the C++ compares after serializing.
    type EntryMap = BTreeMap<String, String>;

    const TEST_CLIENT: &str = "Test";

    fn serialize(id: &str, data: &str) -> Vec<u8> {
        format!("{id}={data}").into_bytes()
    }

    fn serialize_model(model: &EntryMap) -> Vec<Vec<u8>> {
        model.iter().map(|(id, data)| serialize(id, data)).collect()
    }

    /// `ExpectEntryPointersEquals`: the same entries, in any order.
    fn expect_entries_equal(expected: &EntryMap, actual: &[Vec<u8>]) {
        let mut want = serialize_model(expected);
        want.sort();
        let mut got = actual.to_vec();
        got.sort();
        assert_eq!(got, want);
    }

    fn small_model() -> EntryMap {
        [
            ("0", "http://foo.com/1"),
            ("1", "http://bar.com/all"),
            ("2", "http://baz.com/1"),
        ]
        .into_iter()
        .map(|(id, data)| (id.to_owned(), data.to_owned()))
        .collect()
    }

    fn range_test_model() -> EntryMap {
        [
            ("a", "entry_a"),
            ("b", "entry_b"),
            ("c", "entry_c"),
            ("d", "entry_d"),
            ("e", "entry_e"),
        ]
        .into_iter()
        .map(|(id, data)| (id.to_owned(), data.to_owned()))
        .collect()
    }

    fn save_pairs(model: &EntryMap) -> KeyValueVector {
        model
            .iter()
            .map(|(id, data)| (id.as_bytes().to_vec(), serialize(id, data)))
            .collect()
    }

    fn simple_options() -> Options {
        Options::from(create_simple_options(false))
    }

    fn context(env: Rc<MemoryEnv>) -> DbContext {
        DbContext {
            env,
            features: FeatureList::default(),
        }
    }

    fn zero_filter() -> KeyFilter {
        Rc::new(|key: &[u8]| key == b"0".as_slice())
    }

    fn slot<T>() -> Rc<RefCell<Option<T>>> {
        Rc::new(RefCell::new(None))
    }

    /// The fields of [`Options`] that the mock records, as `OptionsEq` compares
    /// them: `create_if_missing`, `paranoid_checks`, `max_open_files` and
    /// `write_buffer_size`.
    type OptionFields = (bool, bool, i32, usize);

    fn option_fields(options: &Options) -> OptionFields {
        (
            options.create_if_missing,
            options.paranoid_checks,
            options.max_open_files,
            options.write_buffer_size,
        )
    }

    /// The mock of `LevelDB` that the tests of `UniqueProtoDatabase` use. It
    /// records each call and answers with the results that the test sets.
    #[derive(Default)]
    struct MockDb {
        init_status: Status,
        /// The directory and the options of each Init.
        init_calls: Vec<(PathBuf, OptionFields)>,
        destroy_status: Status,
        destroy_calls: usize,
        save_result: bool,
        save_calls: Vec<(KeyValueVector, KeyVector)>,
        update_result: bool,
        update_prefixes: Vec<Vec<u8>>,
        load_result: bool,
        load_calls: usize,
        /// The entries that a LoadKeysAndEntriesWhile call returns.
        load_while_model: KeyValueMap,
        get_success: bool,
        get_model: KeyValueMap,
    }

    impl LevelDbApi for MockDb {
        fn init_with_destroy_on_corruption(
            &mut self,
            database_dir: &Path,
            options: &Options,
            _destroy_on_corruption: bool,
        ) -> Status {
            self.init_calls
                .push((database_dir.to_path_buf(), option_fields(options)));
            self.init_status.clone()
        }

        fn save(
            &mut self,
            entries_to_save: &KeyValueVector,
            keys_to_remove: &KeyVector,
            _status: &mut Status,
        ) -> bool {
            self.save_calls
                .push((entries_to_save.clone(), keys_to_remove.clone()));
            self.save_result
        }

        fn update_with_remove_filter_and_prefix(
            &mut self,
            _entries_to_save: &KeyValueVector,
            _delete_key_filter: Option<&KeyFilter>,
            target_prefix: &[u8],
            _status: &mut Status,
        ) -> bool {
            self.update_prefixes.push(target_prefix.to_vec());
            self.update_result
        }

        fn load_with_filter_and_options(
            &mut self,
            _filter: Option<&KeyFilter>,
            _entries: &mut ValueVector,
            _options: ReadOptions,
            _target_prefix: &[u8],
        ) -> bool {
            self.load_calls += 1;
            self.load_result
        }

        fn load_keys_and_entries_while(
            &mut self,
            keys_entries: &mut KeyValueMap,
            _options: ReadOptions,
            _start_key: &[u8],
            _controller: &KeyIteratorController,
        ) -> bool {
            for (key, value) in &self.load_while_model {
                keys_entries.insert(key.clone(), value.clone());
            }
            true
        }

        fn get(
            &mut self,
            key: &[u8],
            found: &mut bool,
            entry: &mut Vec<u8>,
            _status: &mut Status,
        ) -> bool {
            if !self.get_success {
                return false;
            }
            match self.get_model.get(key) {
                Some(value) => {
                    *found = true;
                    *entry = value.clone();
                }
                None => *found = false,
            }
            true
        }

        fn destroy(&mut self) -> Status {
            self.destroy_calls += 1;
            self.destroy_status.clone()
        }
    }

    fn mock_db(setup: impl FnOnce(&mut MockDb)) -> Rc<RefCell<MockDb>> {
        let mut mock = MockDb::default();
        setup(&mut mock);
        Rc::new(RefCell::new(mock))
    }

    /// The C++ fixture: a database with no directory, through `InitWithDatabase`
    /// with `destroy_on_corruption` false, as `ProtoDatabaseSelector` calls it.
    fn init_with(
        queue: &TaskQueue,
        db: &mut UniqueProtoDatabase,
        shared: SharedLevelDb,
        path: &str,
        options: &Options,
    ) -> Rc<RefCell<Option<InitStatus>>> {
        let status = slot();
        let s = status.clone();
        db.init_with_database(
            shared,
            Path::new(path),
            options,
            false,
            Box::new(move |init| *s.borrow_mut() = Some(init)),
        );
        queue.run_until_idle();
        status
    }

    fn mock_fixture(queue: &TaskQueue) -> (UniqueProtoDatabase, Rc<RefCell<MockDb>>) {
        let env = Rc::new(MemoryEnv::default());
        (
            UniqueProtoDatabase::new(queue.clone(), context(env)),
            mock_db(|_| {}),
        )
    }

    #[test]
    fn test_db_init_success() {
        let queue = TaskQueue::default();
        let (mut db, mock) = mock_fixture(&queue);
        let shared: SharedLevelDb = mock.clone();
        let status = init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        assert_eq!(*status.borrow(), Some(InitStatus::Ok));
        assert_eq!(
            mock.borrow().init_calls,
            vec![(
                PathBuf::from("/fake/path"),
                option_fields(&simple_options())
            )]
        );
    }

    #[test]
    fn test_db_init_failure() {
        let queue = TaskQueue::default();
        let (mut db, mock) = mock_fixture(&queue);
        mock.borrow_mut().init_status = Status::io_error("");
        let options = Options {
            create_if_missing: true,
            ..Options::default()
        };
        let shared: SharedLevelDb = mock.clone();
        let status = init_with(&queue, &mut db, shared, "/fake/path", &options);
        assert_eq!(*status.borrow(), Some(InitStatus::Error));
        assert_eq!(
            mock.borrow().init_calls,
            vec![(PathBuf::from("/fake/path"), option_fields(&options))]
        );
    }

    #[test]
    fn test_db_destroy_success() {
        let queue = TaskQueue::default();
        let (mut db, mock) = mock_fixture(&queue);
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let destroyed = slot();
        let d = destroyed.clone();
        db.destroy(Box::new(move |ok| *d.borrow_mut() = Some(ok)));
        queue.run_until_idle();
        assert_eq!(*destroyed.borrow(), Some(true));
        assert_eq!(mock.borrow().destroy_calls, 1);
    }

    #[test]
    fn test_db_destroy_failure() {
        let queue = TaskQueue::default();
        let (mut db, mock) = mock_fixture(&queue);
        mock.borrow_mut().destroy_status = Status::io_error("");
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let destroyed = slot();
        let d = destroyed.clone();
        db.destroy(Box::new(move |ok| *d.borrow_mut() = Some(ok)));
        queue.run_until_idle();
        assert_eq!(*destroyed.borrow(), Some(false));
    }

    #[test]
    fn test_db_load_success() {
        let queue = TaskQueue::default();
        let model = small_model();
        let mock = mock_db(|m| m.load_while_model = save_pairs(&model).into_iter().collect());
        let (mut db, _) = mock_fixture(&queue);
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let loaded = slot();
        let l = loaded.clone();
        db.load_keys_and_entries(Box::new(move |ok, entries| {
            *l.borrow_mut() = Some((ok, entries));
        }));
        queue.run_until_idle();
        let (ok, entries) = loaded.borrow_mut().take().expect("called");
        assert!(ok);
        let actual: Vec<Vec<u8>> = entries.unwrap_or_default().into_values().collect();
        expect_entries_equal(&model, &actual);
    }

    #[test]
    fn test_db_load_failure() {
        let queue = TaskQueue::default();
        let (mut db, mock) = mock_fixture(&queue);
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let loaded = slot();
        let l = loaded.clone();
        db.load_entries(Box::new(move |ok, entries| {
            *l.borrow_mut() = Some((ok, entries));
        }));
        queue.run_until_idle();
        let (ok, entries) = loaded.borrow_mut().take().expect("called");
        assert!(!ok);
        assert_eq!(entries, Some(Vec::new()));
        assert_eq!(mock.borrow().load_calls, 1);
    }

    /// Saves `model` into `db`, which must be initialized.
    fn save_model(
        queue: &TaskQueue,
        db: &UniqueProtoDatabase,
        model: &EntryMap,
    ) -> Rc<RefCell<Option<bool>>> {
        let saved = slot();
        let s = saved.clone();
        db.update_entries(
            save_pairs(model),
            Vec::new(),
            Box::new(move |ok| *s.borrow_mut() = Some(ok)),
        );
        queue.run_until_idle();
        saved
    }

    fn load_in_range(
        queue: &TaskQueue,
        db: &UniqueProtoDatabase,
        start: &str,
        end: &str,
    ) -> Option<KeyValueMap> {
        let loaded = slot();
        let l = loaded.clone();
        db.load_keys_and_entries_in_range(
            start.as_bytes(),
            end.as_bytes(),
            Box::new(move |ok, entries| {
                assert!(ok);
                *l.borrow_mut() = Some(entries);
            }),
        );
        queue.run_until_idle();
        let taken = loaded.borrow_mut().take();
        taken.flatten()
    }

    #[test]
    fn test_db_load_in_range_success() {
        let queue = TaskQueue::default();
        let env = Rc::new(MemoryEnv::default());
        let model = range_test_model();
        let mut db = UniqueProtoDatabase::new(queue.clone(), context(env.clone()));
        let inner = Rc::new(RefCell::new(LevelDb::new(TEST_CLIENT, context(env))));
        let shared: SharedLevelDb = inner.clone();
        let status = init_with(&queue, &mut db, shared, "/temp", &simple_options());
        assert_eq!(*status.borrow(), Some(InitStatus::Ok));
        assert_eq!(*save_model(&queue, &db, &model).borrow(), Some(true));

        let expected: EntryMap = ["b", "c", "d"]
            .into_iter()
            .map(|id| (id.to_owned(), model[id].clone()))
            .collect();
        let loaded = load_in_range(&queue, &db, "b", "d").unwrap_or_default();
        let actual: Vec<Vec<u8>> = loaded.into_values().collect();
        expect_entries_equal(&expected, &actual);
    }

    #[test]
    fn test_db_load_in_range_success_same_key() {
        let queue = TaskQueue::default();
        let env = Rc::new(MemoryEnv::default());
        let model = range_test_model();
        let mut db = UniqueProtoDatabase::new(queue.clone(), context(env.clone()));
        let inner = Rc::new(RefCell::new(LevelDb::new(TEST_CLIENT, context(env))));
        init_with(&queue, &mut db, inner, "/temp", &simple_options());
        assert_eq!(*save_model(&queue, &db, &model).borrow(), Some(true));

        let expected: EntryMap = [("d".to_owned(), model["d"].clone())].into_iter().collect();
        let loaded = load_in_range(&queue, &db, "d", "d").unwrap_or_default();
        let actual: Vec<Vec<u8>> = loaded.into_values().collect();
        expect_entries_equal(&expected, &actual);
    }

    #[test]
    fn test_db_get_success() {
        let queue = TaskQueue::default();
        let model = small_model();
        let mock = mock_db(|m| {
            m.get_success = true;
            m.get_model = save_pairs(&model).into_iter().collect();
        });
        let (mut db, _) = mock_fixture(&queue);
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let got = slot();
        let g = got.clone();
        db.get_entry(
            b"1",
            Box::new(move |ok, entry| *g.borrow_mut() = Some((ok, entry))),
        );
        queue.run_until_idle();
        let (ok, entry) = got.borrow_mut().take().expect("called");
        assert!(ok);
        assert_eq!(entry, Some(serialize("1", &model["1"])));
    }

    #[test]
    fn test_db_remove_keys() {
        let queue = TaskQueue::default();
        let (mut db, mock) = mock_fixture(&queue);
        mock.borrow_mut().update_result = true;
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let removed = slot();
        let r = removed.clone();
        db.remove_keys_for_testing(
            Some(Rc::new(|_: &[u8]| true)),
            b"test_prefix",
            Box::new(move |ok| *r.borrow_mut() = Some(ok)),
        );
        queue.run_until_idle();
        assert_eq!(*removed.borrow(), Some(true));
        assert_eq!(mock.borrow().update_prefixes, vec![b"test_prefix".to_vec()]);
    }

    #[test]
    fn test_db_save_and_load_keys() {
        let queue = TaskQueue::default();
        let env = Rc::new(MemoryEnv::default());
        let dir = PathBuf::from("/temp");
        let mut db =
            UniqueProtoDatabase::with_directory(dir, simple_options(), queue.clone(), context(env));
        let initialized = slot();
        let i = initialized.clone();
        db.init(
            TEST_CLIENT,
            Box::new(move |status| *i.borrow_mut() = Some(status)),
        );
        queue.run_until_idle();
        assert_eq!(*initialized.borrow(), Some(InitStatus::Ok));

        let data: KeyValueVector = ["0", "1", "2"]
            .into_iter()
            .map(|id| (id.as_bytes().to_vec(), b"some data".to_vec()))
            .collect();
        let saved = slot();
        let s = saved.clone();
        db.update_entries(
            data,
            Vec::new(),
            Box::new(move |ok| *s.borrow_mut() = Some(ok)),
        );
        queue.run_until_idle();
        assert_eq!(*saved.borrow(), Some(true));

        let keys = slot();
        let k = keys.clone();
        db.load_keys(Box::new(move |ok, keys| *k.borrow_mut() = Some((ok, keys))));
        queue.run_until_idle();
        let (ok, keys) = keys.borrow_mut().take().expect("called");
        assert!(ok);
        let mut keys = keys.unwrap_or_default();
        keys.sort();
        assert_eq!(keys, vec![b"0".to_vec(), b"1".to_vec(), b"2".to_vec()]);

        // Shut the database down.
        drop(db);
        queue.run_until_idle();
    }

    #[test]
    fn test_db_get_not_found() {
        let queue = TaskQueue::default();
        let model = small_model();
        let mock = mock_db(|m| {
            m.get_success = true;
            m.get_model = save_pairs(&model).into_iter().collect();
        });
        let (mut db, _) = mock_fixture(&queue);
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let got = slot();
        let g = got.clone();
        db.get_entry(
            b"does_not_exist",
            Box::new(move |ok, entry| *g.borrow_mut() = Some((ok, entry))),
        );
        queue.run_until_idle();
        assert_eq!(*got.borrow(), Some((true, None)));
    }

    #[test]
    fn test_db_get_failure() {
        let queue = TaskQueue::default();
        let (mut db, mock) = mock_fixture(&queue);
        mock.borrow_mut().get_success = false;
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let got = slot();
        let g = got.clone();
        db.get_entry(
            b"does_not_exist",
            Box::new(move |ok, entry| *g.borrow_mut() = Some((ok, entry))),
        );
        queue.run_until_idle();
        assert_eq!(*got.borrow(), Some((false, None)));
    }

    #[test]
    fn test_db_save_success() {
        let queue = TaskQueue::default();
        let model = small_model();
        let mock = mock_db(|m| m.save_result = true);
        let (mut db, _) = mock_fixture(&queue);
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let saved = save_model(&queue, &db, &model);
        assert_eq!(*saved.borrow(), Some(true));
        let calls = mock.borrow().save_calls.clone();
        assert_eq!(calls.len(), 1);
        let actual: Vec<Vec<u8>> = calls[0].0.iter().map(|(_, value)| value.clone()).collect();
        expect_entries_equal(&model, &actual);
        assert!(calls[0].1.is_empty());
    }

    #[test]
    fn test_db_save_failure() {
        let queue = TaskQueue::default();
        let (mut db, mock) = mock_fixture(&queue);
        mock.borrow_mut().save_result = false;
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let saved = save_model(&queue, &db, &EntryMap::new());
        assert_eq!(*saved.borrow(), Some(false));
    }

    #[test]
    fn test_db_remove_success() {
        let queue = TaskQueue::default();
        let model = small_model();
        let mock = mock_db(|m| m.save_result = true);
        let (mut db, _) = mock_fixture(&queue);
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let keys: KeyVector = model.keys().map(|id| id.as_bytes().to_vec()).collect();
        let removed = slot();
        let r = removed.clone();
        db.update_entries(
            Vec::new(),
            keys.clone(),
            Box::new(move |ok| *r.borrow_mut() = Some(ok)),
        );
        queue.run_until_idle();
        assert_eq!(*removed.borrow(), Some(true));
        assert_eq!(mock.borrow().save_calls, vec![(Vec::new(), keys)]);
    }

    #[test]
    fn test_db_remove_failure() {
        let queue = TaskQueue::default();
        let (mut db, mock) = mock_fixture(&queue);
        mock.borrow_mut().save_result = false;
        let shared: SharedLevelDb = mock.clone();
        init_with(&queue, &mut db, shared, "/fake/path", &simple_options());
        let removed = slot();
        let r = removed.clone();
        db.update_entries(
            Vec::new(),
            Vec::new(),
            Box::new(move |ok| *r.borrow_mut() = Some(ok)),
        );
        queue.run_until_idle();
        assert_eq!(*removed.borrow(), Some(false));
    }

    #[test]
    fn test_db_destruction() {
        let queue = TaskQueue::default();
        let env = Rc::new(MemoryEnv::default());
        let mut db = UniqueProtoDatabase::with_directory(
            PathBuf::from("/temp"),
            simple_options(),
            queue.clone(),
            context(env),
        );
        let initialized = slot();
        let i = initialized.clone();
        db.init(
            TEST_CLIENT,
            Box::new(move |status| *i.borrow_mut() = Some(status)),
        );
        queue.run_until_idle();
        assert_eq!(*initialized.borrow(), Some(InitStatus::Ok));
        drop(db);
        // Runs the deletion of the database, which the drop posted.
        queue.run_until_idle();
    }

    #[test]
    fn test_db_destroy() {
        let queue = TaskQueue::default();
        let env = Rc::new(MemoryEnv::default());
        let dir = PathBuf::from("/temp");
        let mut db = UniqueProtoDatabase::with_directory(
            dir.clone(),
            simple_options(),
            queue.clone(),
            context(env.clone()),
        );
        let initialized = slot();
        let i = initialized.clone();
        db.init(
            TEST_CLIENT,
            Box::new(move |status| *i.borrow_mut() = Some(status)),
        );
        queue.run_until_idle();
        assert_eq!(*initialized.borrow(), Some(InitStatus::Ok));

        let destroyed = slot();
        let d = destroyed.clone();
        db.destroy(Box::new(move |ok| *d.borrow_mut() = Some(ok)));
        queue.run_until_idle();
        assert_eq!(*destroyed.borrow(), Some(true));
        // The directory is gone.
        assert!(!env.exists(&dir));
    }

    /// `TestLevelDBSaveAndLoad`: saves the small model, and loads it back, with
    /// or without a close and reopen in between.
    fn test_level_db_save_and_load(close_after_save: bool) {
        let env = Rc::new(MemoryEnv::default());
        let dir = Path::new("/temp");
        let model = small_model();
        let save_entries = save_pairs(&model);
        let mut db = LevelDb::new(TEST_CLIENT, context(env.clone()));
        assert!(db.init(dir, &simple_options()));
        let mut status = Status::default();
        assert!(db.save(&save_entries, &Vec::new(), &mut status));
        if close_after_save {
            drop(db);
            db = LevelDb::new(TEST_CLIENT, context(env.clone()));
            assert!(db.init(dir, &simple_options()));
        }
        let mut load_entries = ValueVector::new();
        assert!(db.load(&mut load_entries));
        expect_entries_equal(&model, &load_entries);
    }

    #[test]
    fn test_db_save_and_load() {
        test_level_db_save_and_load(false);
    }

    #[test]
    fn test_db_close_and_reopen() {
        test_level_db_save_and_load(true);
    }

    #[test]
    fn test_db_load_with_filter() {
        let env = Rc::new(MemoryEnv::default());
        let model = small_model();
        let mut db = LevelDb::new(TEST_CLIENT, context(env));
        assert!(db.init(Path::new("/temp"), &simple_options()));
        let mut status = Status::default();
        assert!(db.save(&save_pairs(&model), &Vec::new(), &mut status));
        let mut load_entries = ValueVector::new();
        assert!(db.load_with_filter(Some(&zero_filter()), &mut load_entries));
        assert_eq!(load_entries.len(), 1);
        assert_eq!(load_entries.first(), Some(&serialize("0", &model["0"])));
    }

    #[test]
    fn test_db_load_keys_and_entries() {
        let env = Rc::new(MemoryEnv::default());
        let model = small_model();
        let mut db = LevelDb::new(TEST_CLIENT, context(env));
        assert!(db.init(Path::new("/temp"), &simple_options()));
        let mut status = Status::default();
        assert!(db.save(&save_pairs(&model), &Vec::new(), &mut status));
        let mut load_keys_entries = KeyValueMap::new();
        assert!(db.load_keys_and_entries(&mut load_keys_entries));
        assert_eq!(load_keys_entries.len(), model.len());
        for (key, value) in &load_keys_entries {
            let id = String::from_utf8_lossy(key).into_owned();
            assert_eq!(value, &serialize(&id, &model[&id]));
        }
    }

    #[test]
    fn test_db_load_keys_and_entries_while() {
        let env = Rc::new(MemoryEnv::default());
        let model = range_test_model();
        let mut db = LevelDb::new(TEST_CLIENT, context(env));
        assert!(db.init(Path::new("/temp"), &simple_options()));
        let mut status = Status::default();
        assert!(db.save(&save_pairs(&model), &Vec::new(), &mut status));
        let mut load_keys_entries = KeyValueMap::new();
        let range_end: KeyFilter = Rc::new(|key: &[u8]| key <= b"d".as_slice());
        assert!(db.load_keys_and_entries_while_with_filters(
            None,
            &mut load_keys_entries,
            ReadOptions::default(),
            b"b",
            Some(&range_end),
        ));
        let expected: EntryMap = ["b", "c", "d"]
            .into_iter()
            .map(|id| (id.to_owned(), model[id].clone()))
            .collect();
        assert_eq!(load_keys_entries.len(), expected.len());
        for (key, value) in &load_keys_entries {
            let id = String::from_utf8_lossy(key).into_owned();
            assert_eq!(value, &serialize(&id, &expected[&id]));
        }
    }

    #[test]
    fn test_db_init_fail() {
        let env = Rc::new(MemoryEnv::default());
        let options = Options {
            create_if_missing: false,
            ..Options::default()
        };
        let mut db = LevelDb::new(TEST_CLIENT, context(env));
        let mut load_entries = ValueVector::new();
        assert!(!db.init(Path::new("/temp"), &options));
        assert!(!db.load(&mut load_entries));
        let mut status = Status::default();
        assert!(!db.save(&Vec::new(), &Vec::new(), &mut status));
    }

    #[test]
    fn test_memory_database() {
        let env = Rc::new(MemoryEnv::default());
        let mut db = LevelDb::new(TEST_CLIENT, context(env));
        assert!(db.init(Path::new(""), &simple_options()));
        let mut load_entries = ValueVector::new();
        assert!(db.load(&mut load_entries));
        assert!(load_entries.is_empty());
        let mut status = Status::default();
        assert!(db.save(
            &vec![(b"foo".to_vec(), b"bar".to_vec())],
            &Vec::new(),
            &mut status
        ));
        let mut second_load_entries = ValueVector::new();
        assert!(db.load(&mut second_load_entries));
        assert_eq!(second_load_entries.len(), 1);
    }

    #[test]
    fn test_corrupt_db_reset() {
        let env = Rc::new(MemoryEnv::default());
        let dir = Path::new("/temp");
        // Create a database, write some data, and then close the db.
        {
            let mut db = LevelDb::new(TEST_CLIENT, context(env.clone()));
            assert!(db.init(dir, &simple_options()));
            let mut status = Status::default();
            assert!(db.save(
                &vec![(b"TheKey".to_vec(), b"KeyValue".to_vec())],
                &Vec::new(),
                &mut status
            ));
        }
        assert!(env.corrupt_closed_db_for_testing(dir));

        // Open the corrupt database. It succeeds, and destroys the corrupt one.
        let mut db = LevelDb::new(TEST_CLIENT, context(env.clone()));
        let options = Options {
            paranoid_checks: true,
            ..simple_options()
        };
        assert!(db.init(dir, &options));
        let mut found = true;
        let mut value = Vec::new();
        let mut status = Status::default();
        assert!(db.get(b"TheKey", &mut found, &mut value, &mut status));
        assert!(value.is_empty());
        assert!(!found);
    }

    /// `InitWithDatabase` ignores its `destroy_on_corruption` argument in C++,
    /// so a corrupt database is destroyed and opened again even when the caller
    /// passes false.
    #[test]
    fn init_with_database_destroys_a_corrupt_database_even_when_asked_not_to() {
        let queue = TaskQueue::default();
        let env = Rc::new(MemoryEnv::default());
        let dir = "/corrupt";
        let options = Options {
            create_if_missing: true,
            ..simple_options()
        };
        {
            let mut db = LevelDb::new(TEST_CLIENT, context(env.clone()));
            assert!(db.init(Path::new(dir), &options));
            let mut status = Status::default();
            assert!(db.save(
                &vec![(b"TheKey".to_vec(), b"KeyValue".to_vec())],
                &Vec::new(),
                &mut status
            ));
        }
        assert!(env.corrupt_closed_db_for_testing(Path::new(dir)));

        let mut db = UniqueProtoDatabase::new(queue.clone(), context(env.clone()));
        let shared: SharedLevelDb = Rc::new(RefCell::new(LevelDb::new(
            TEST_CLIENT,
            context(env.clone()),
        )));
        let status = init_with(&queue, &mut db, shared, dir, &options);
        assert_eq!(*status.borrow(), Some(InitStatus::Ok));
    }

    #[test]
    fn test_db_delete_with_filter() {
        let env = Rc::new(MemoryEnv::default());
        let model = small_model();
        let save_entries = save_pairs(&model);
        let mut db = LevelDb::new(TEST_CLIENT, context(env));
        assert!(db.init(Path::new("/temp"), &simple_options()));
        let mut status = Status::default();
        assert!(db.update_with_remove_filter(&save_entries, None, &mut status));

        // Make sure the "0" entry is in the database.
        let mut load_entries = ValueVector::new();
        assert!(db.load_with_filter(Some(&zero_filter()), &mut load_entries));
        assert_eq!(load_entries.len(), 1);

        // Delete the "0" entry.
        assert!(db.update_with_remove_filter(&Vec::new(), Some(&zero_filter()), &mut status));

        // Make sure the "0" entry is not there.
        let mut load_entries = ValueVector::new();
        assert!(db.load_with_filter(Some(&zero_filter()), &mut load_entries));
        assert!(load_entries.is_empty());
    }
}
