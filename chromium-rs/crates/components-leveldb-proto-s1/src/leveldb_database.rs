// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/leveldb_database.{h,cc}`.
//!
//! The C++ class has virtual methods, and the tests replace them with mocks.
//! [`LevelDbApi`] is that interface. Its primitive methods are the ones that
//! `LevelDB` implements against the database. The other methods have default
//! bodies that call the primitives, as the C++ overloads do, so a mock that
//! overrides one of them changes what the callers see.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_history_s1::proto_database::{KeyFilter, KeyIteratorAction, KeyIteratorController};

use crate::leveldb::{
    Db, DbEnv, MemoryEnv, Options, ReadOptions, Status, WriteBatch, WriteOptions,
};
use components_trusted_vault_s2::leveldb_proto_feature_list::LEVEL_DB_PROTO_ASYNC_WRITE;

/// `std::vector<std::pair<std::string, std::string>>`: key and value pairs.
pub type KeyValueVector = Vec<(Vec<u8>, Vec<u8>)>;
/// `KeyVector`.
pub type KeyVector = Vec<Vec<u8>>;
/// `ValueVector`.
pub type ValueVector = Vec<Vec<u8>>;
/// `KeyValueMap`: `std::map<std::string, std::string>`, in key order.
pub type KeyValueMap = BTreeMap<Vec<u8>, Vec<u8>>;

/// The environment and the feature state that a database uses. `base::Feature`
/// state is global in C++. It is passed here instead.
#[derive(Clone)]
pub struct DbContext {
    /// Opens and destroys databases for the databases that name no environment.
    pub env: Rc<dyn DbEnv>,
    pub features: FeatureList,
}

/// `LevelDB` as a trait. The `Option<&KeyFilter>` arguments are C++ `KeyFilter`
/// values that may be null, where `None` means a null filter.
pub trait LevelDbApi {
    /// `LevelDB::Init(database_dir, options)`. Returns whether the database
    /// opened. It destroys a corrupt database.
    fn init(&mut self, database_dir: &Path, options: &Options) -> bool {
        self.init_with_destroy_on_corruption(database_dir, options, true)
            .is_ok()
    }

    /// `LevelDB::Init(database_dir, options, destroy_on_corruption)`.
    fn init_with_destroy_on_corruption(
        &mut self,
        database_dir: &Path,
        options: &Options,
        destroy_on_corruption: bool,
    ) -> Status;

    /// `LevelDB::Save`: writes `entries_to_save`, then deletes `keys_to_remove`.
    fn save(
        &mut self,
        entries_to_save: &KeyValueVector,
        keys_to_remove: &KeyVector,
        status: &mut Status,
    ) -> bool;

    /// `LevelDB::UpdateWithRemoveFilter` without a target prefix.
    fn update_with_remove_filter(
        &mut self,
        entries_to_save: &KeyValueVector,
        delete_key_filter: Option<&KeyFilter>,
        status: &mut Status,
    ) -> bool {
        self.update_with_remove_filter_and_prefix(entries_to_save, delete_key_filter, &[], status)
    }

    /// `LevelDB::UpdateWithRemoveFilter` with a target prefix. The entries to
    /// save are added to the batch before the deletes, so a delete of the same
    /// key wins, as it does in LevelDB.
    fn update_with_remove_filter_and_prefix(
        &mut self,
        entries_to_save: &KeyValueVector,
        delete_key_filter: Option<&KeyFilter>,
        target_prefix: &[u8],
        status: &mut Status,
    ) -> bool;

    /// `LevelDB::Load`.
    fn load(&mut self, entries: &mut ValueVector) -> bool {
        self.load_with_filter(None, entries)
    }

    /// `LevelDB::LoadWithFilter` without read options or a prefix.
    fn load_with_filter(&mut self, filter: Option<&KeyFilter>, entries: &mut ValueVector) -> bool {
        self.load_with_filter_and_options(filter, entries, ReadOptions::default(), &[])
    }

    /// `LevelDB::LoadWithFilter`. The values are appended in key order.
    fn load_with_filter_and_options(
        &mut self,
        filter: Option<&KeyFilter>,
        entries: &mut ValueVector,
        options: ReadOptions,
        target_prefix: &[u8],
    ) -> bool {
        let mut keys_entries = KeyValueMap::new();
        if !self.load_keys_and_entries_with_filter_and_options(
            filter,
            &mut keys_entries,
            options,
            target_prefix,
        ) {
            return false;
        }
        entries.extend(keys_entries.into_values());
        true
    }

    /// `LevelDB::LoadKeysAndEntries`.
    fn load_keys_and_entries(&mut self, keys_entries: &mut KeyValueMap) -> bool {
        self.load_keys_and_entries_with_filter(None, keys_entries)
    }

    /// `LevelDB::LoadKeysAndEntriesWithFilter` without read options or a prefix.
    fn load_keys_and_entries_with_filter(
        &mut self,
        filter: Option<&KeyFilter>,
        keys_entries: &mut KeyValueMap,
    ) -> bool {
        self.load_keys_and_entries_with_filter_and_options(
            filter,
            keys_entries,
            ReadOptions::default(),
            &[],
        )
    }

    /// `LevelDB::LoadKeysAndEntriesWithFilter`. Loads the entries from the
    /// prefix on, and stops at the first key that does not start with it.
    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        filter: Option<&KeyFilter>,
        keys_entries: &mut KeyValueMap,
        options: ReadOptions,
        target_prefix: &[u8],
    ) -> bool {
        let prefix = target_prefix.to_vec();
        let prefix_stop: KeyFilter = Rc::new(move |key: &[u8]| key.starts_with(&prefix));
        self.load_keys_and_entries_while_with_filters(
            filter,
            keys_entries,
            options,
            target_prefix,
            Some(&prefix_stop),
        )
    }

    /// `LevelDB::LoadKeysAndEntriesWhile` with a key filter and a
    /// `while_callback`, which decides whether to keep scanning.
    fn load_keys_and_entries_while_with_filters(
        &mut self,
        filter: Option<&KeyFilter>,
        keys_entries: &mut KeyValueMap,
        options: ReadOptions,
        start_key: &[u8],
        while_callback: Option<&KeyFilter>,
    ) -> bool {
        let controller: KeyIteratorController = {
            let while_callback = while_callback.cloned();
            let filter = filter.cloned();
            Rc::new(move |key: &[u8]| {
                LevelDb::compute_iterator_action(while_callback.as_ref(), filter.as_ref(), key)
            })
        };
        self.load_keys_and_entries_while(keys_entries, options, start_key, &controller)
    }

    /// `LevelDB::LoadKeysAndEntriesWhile`: scans from `start_key` in key order.
    /// The controller says for each key whether to load it and whether to go on.
    /// A key that is loaded is inserted only if it is not in `keys_entries`
    /// yet, as `std::map::insert` does.
    fn load_keys_and_entries_while(
        &mut self,
        keys_entries: &mut KeyValueMap,
        options: ReadOptions,
        start_key: &[u8],
        controller: &KeyIteratorController,
    ) -> bool;

    /// `LevelDB::LoadKeys`.
    fn load_keys(&mut self, keys: &mut KeyVector) -> bool {
        self.load_keys_with_prefix(&[], keys)
    }

    /// `LevelDB::LoadKeys` with a target prefix. Reads without filling the
    /// block cache.
    fn load_keys_with_prefix(&mut self, target_prefix: &[u8], keys: &mut KeyVector) -> bool {
        let options = ReadOptions { fill_cache: false };
        let mut keys_entries = KeyValueMap::new();
        if !self.load_keys_and_entries_with_filter_and_options(
            None,
            &mut keys_entries,
            options,
            target_prefix,
        ) {
            return false;
        }
        keys.extend(keys_entries.into_keys());
        true
    }

    /// `LevelDB::Get`. Sets `found` to whether the key exists, and `entry` to
    /// its value when it does.
    fn get(
        &mut self,
        key: &[u8],
        found: &mut bool,
        entry: &mut Vec<u8>,
        status: &mut Status,
    ) -> bool;

    /// `LevelDB::Destroy`: closes the database and deletes its directory.
    fn destroy(&mut self) -> Status;
}

/// `leveldb_proto::LevelDB`. Calls on one instance must not overlap. The
/// client name is only used for UMA names in C++, which the port does not
/// record, so it is not kept.
pub struct LevelDb {
    context: DbContext,
    db: Option<Box<dyn Db>>,
    database_dir: PathBuf,
    open_options: Options,
}

impl LevelDb {
    /// `LevelDB(const char* client_name)`. It does not open a database.
    pub fn new(_client_name: &str, context: DbContext) -> Self {
        Self {
            context,
            db: None,
            database_dir: PathBuf::new(),
            open_options: Options::default(),
        }
    }

    /// `LevelDB::ComputeIteratorAction`. Returns `SkipAndStop` when
    /// `while_callback` is null or false for the key. Skips the entries that
    /// `filter` rejects, and loads the others. A null filter loads everything.
    pub fn compute_iterator_action(
        while_callback: Option<&KeyFilter>,
        filter: Option<&KeyFilter>,
        key: &[u8],
    ) -> KeyIteratorAction {
        debug_assert!(while_callback.is_some());
        let Some(while_callback) = while_callback else {
            return KeyIteratorAction::SkipAndStop;
        };
        if !while_callback(key) {
            return KeyIteratorAction::SkipAndStop;
        }
        match filter {
            None => KeyIteratorAction::LoadAndContinue,
            Some(filter) if filter(key) => KeyIteratorAction::LoadAndContinue,
            Some(_) => KeyIteratorAction::SkipAndContinue,
        }
    }

    /// The environment that opens the database: the one in the options, or the
    /// caller's.
    fn env(&self) -> Rc<dyn DbEnv> {
        self.open_options
            .env
            .clone()
            .unwrap_or_else(|| self.context.env.clone())
    }

    /// `leveldb_env::OpenDB(open_options_, path, &db_)`. On failure the database
    /// is not open.
    fn open_db(&mut self) -> Status {
        self.db = None;
        let env = self.env();
        match env.open(&self.database_dir, &self.open_options) {
            Ok(db) => {
                self.db = Some(db);
                Status::default()
            }
            Err(status) => status,
        }
    }
}

impl LevelDbApi for LevelDb {
    fn init_with_destroy_on_corruption(
        &mut self,
        database_dir: &Path,
        options: &Options,
        destroy_on_corruption: bool,
    ) -> Status {
        self.database_dir = database_dir.to_path_buf();
        self.open_options = options.clone();

        // An empty directory is an in-memory database, in its own environment.
        if database_dir.as_os_str().is_empty() {
            self.open_options.env = Some(Rc::new(MemoryEnv::default()));
        }

        let mut status = self.open_db();
        if destroy_on_corruption && status.is_corruption() {
            let destroy_status = self.destroy();
            if !destroy_status.is_ok() {
                return status;
            }
            status = self.open_db();
            // The status of the second open is returned as it is. The C++ code
            // does not log it, so that corruptions stay countable.
        }
        status
    }

    fn save(
        &mut self,
        entries_to_save: &KeyValueVector,
        keys_to_remove: &KeyVector,
        status: &mut Status,
    ) -> bool {
        let sync = !self
            .context
            .features
            .is_enabled(&LEVEL_DB_PROTO_ASYNC_WRITE);
        let Some(db) = self.db.as_mut() else {
            return false;
        };

        let mut updates = WriteBatch::default();
        for (key, value) in entries_to_save {
            updates.put(key, value);
        }
        for key in keys_to_remove {
            updates.delete(key);
        }

        *status = db.write(WriteOptions { sync }, &updates);
        status.is_ok()
    }

    fn update_with_remove_filter_and_prefix(
        &mut self,
        entries_to_save: &KeyValueVector,
        delete_key_filter: Option<&KeyFilter>,
        target_prefix: &[u8],
        status: &mut Status,
    ) -> bool {
        let sync = !self
            .context
            .features
            .is_enabled(&LEVEL_DB_PROTO_ASYNC_WRITE);
        let Some(db) = self.db.as_mut() else {
            return false;
        };

        let mut updates = WriteBatch::default();
        for (key, value) in entries_to_save {
            updates.put(key, value);
        }

        if let Some(filter) = delete_key_filter {
            // The keys are read before the batch is written, as the C++
            // iterator reads the state before the write.
            for (key, _) in db.entries_from(target_prefix) {
                if !key.starts_with(target_prefix) {
                    break;
                }
                if filter(&key) {
                    updates.delete(&key);
                }
            }
        }

        *status = db.write(WriteOptions { sync }, &updates);
        status.is_ok()
    }

    fn load_keys_and_entries_while(
        &mut self,
        keys_entries: &mut KeyValueMap,
        _options: ReadOptions,
        start_key: &[u8],
        controller: &KeyIteratorController,
    ) -> bool {
        let Some(db) = self.db.as_ref() else {
            return false;
        };

        for (key, value) in db.entries_from(start_key) {
            let action = controller(&key);
            if matches!(
                action,
                KeyIteratorAction::LoadAndContinue | KeyIteratorAction::LoadAndStop
            ) {
                keys_entries.entry(key).or_insert(value);
            }
            if matches!(
                action,
                KeyIteratorAction::LoadAndStop | KeyIteratorAction::SkipAndStop
            ) {
                break;
            }
        }
        true
    }

    fn get(
        &mut self,
        key: &[u8],
        found: &mut bool,
        entry: &mut Vec<u8>,
        status: &mut Status,
    ) -> bool {
        let Some(db) = self.db.as_ref() else {
            return false;
        };

        *status = db.get(key, entry);
        if status.is_ok() {
            *found = true;
            return true;
        }
        if status.is_not_found() {
            *found = false;
            return true;
        }
        false
    }

    fn destroy(&mut self) -> Status {
        // Close the database first, as C++ resets db_ before DestroyDB.
        self.db = None;
        let env = self.env();
        env.destroy(&self.database_dir, &self.open_options)
    }
}

/// Shared handle, as the C++ wrapper keeps a raw pointer to the database.
pub type SharedLevelDb = Rc<RefCell<dyn LevelDbApi>>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn context(env: Rc<MemoryEnv>) -> DbContext {
        DbContext {
            env,
            features: FeatureList::default(),
        }
    }

    fn filter(f: impl Fn(&[u8]) -> bool + 'static) -> KeyFilter {
        Rc::new(f)
    }

    #[test]
    fn compute_iterator_action_follows_the_while_callback_then_the_filter() {
        let while_cb = filter(|key| key <= b"m".as_slice());
        let only_a = filter(|key| key == b"a".as_slice());

        assert_eq!(
            LevelDb::compute_iterator_action(Some(&while_cb), None, b"a"),
            KeyIteratorAction::LoadAndContinue
        );
        assert_eq!(
            LevelDb::compute_iterator_action(Some(&while_cb), Some(&only_a), b"a"),
            KeyIteratorAction::LoadAndContinue
        );
        assert_eq!(
            LevelDb::compute_iterator_action(Some(&while_cb), Some(&only_a), b"b"),
            KeyIteratorAction::SkipAndContinue
        );
        assert_eq!(
            LevelDb::compute_iterator_action(Some(&while_cb), None, b"z"),
            KeyIteratorAction::SkipAndStop
        );
    }

    /// The C++ DCHECK on a null callback is a debug assert, so the release
    /// result is checked here.
    #[cfg(not(debug_assertions))]
    #[test]
    fn compute_iterator_action_with_null_while_callback_stops() {
        assert_eq!(
            LevelDb::compute_iterator_action(None, None, b"a"),
            KeyIteratorAction::SkipAndStop
        );
    }

    #[test]
    fn init_with_missing_directory_and_no_create_fails() {
        let env = Rc::new(MemoryEnv::default());
        let mut db = LevelDb::new("Test", context(env.clone()));
        let options = Options::default();
        assert!(!db.init(Path::new("/missing"), &options));
        let mut values = ValueVector::new();
        assert!(!db.load(&mut values));
        let mut status = Status::default();
        assert!(!db.save(&Vec::new(), &Vec::new(), &mut status));
        assert!(!env.exists(Path::new("/missing")));
    }

    #[test]
    fn save_then_load_round_trips_in_key_order() {
        let env = Rc::new(MemoryEnv::default());
        let mut db = LevelDb::new("Test", context(env.clone()));
        let options = Options {
            create_if_missing: true,
            ..Options::default()
        };
        assert!(db.init(Path::new("/db"), &options));
        let mut status = Status::default();
        let saved = vec![
            (b"2".to_vec(), b"two".to_vec()),
            (b"0".to_vec(), b"zero".to_vec()),
            (b"1".to_vec(), b"one".to_vec()),
        ];
        assert!(db.save(&saved, &Vec::new(), &mut status));
        let mut values = ValueVector::new();
        assert!(db.load(&mut values));
        assert_eq!(
            values,
            vec![b"zero".to_vec(), b"one".to_vec(), b"two".to_vec()]
        );
        let mut keys = KeyVector::new();
        assert!(db.load_keys(&mut keys));
        assert_eq!(keys, vec![b"0".to_vec(), b"1".to_vec(), b"2".to_vec()]);
    }

    #[test]
    fn save_removes_keys_after_writing_entries() {
        let env = Rc::new(MemoryEnv::default());
        let mut db = LevelDb::new("Test", context(env));
        assert!(db.init(
            Path::new("/db"),
            &Options {
                create_if_missing: true,
                ..Options::default()
            }
        ));
        let mut status = Status::default();
        let saved = vec![(b"k".to_vec(), b"v".to_vec())];
        assert!(db.save(&saved, &vec![b"k".to_vec()], &mut status));
        let mut found = true;
        let mut entry = Vec::new();
        assert!(db.get(b"k", &mut found, &mut entry, &mut status));
        assert!(!found);
        assert!(entry.is_empty());
        assert!(status.is_not_found());
    }

    #[test]
    fn get_reports_found_and_missing_keys() {
        let env = Rc::new(MemoryEnv::default());
        let mut db = LevelDb::new("Test", context(env));
        assert!(db.init(
            Path::new("/db"),
            &Options {
                create_if_missing: true,
                ..Options::default()
            }
        ));
        let mut status = Status::default();
        assert!(db.save(
            &vec![(b"a".to_vec(), b"x".to_vec())],
            &Vec::new(),
            &mut status
        ));
        let mut found = false;
        let mut entry = Vec::new();
        assert!(db.get(b"a", &mut found, &mut entry, &mut status));
        assert!(found);
        assert_eq!(entry, b"x".to_vec());
        assert!(db.get(b"b", &mut found, &mut entry, &mut status));
        assert!(!found);
        assert!(status.is_not_found());
    }

    #[test]
    fn corrupt_database_is_destroyed_and_reopened_when_asked() {
        let env = Rc::new(MemoryEnv::default());
        let path = Path::new("/db");
        let options = Options {
            create_if_missing: true,
            ..Options::default()
        };
        {
            let mut db = LevelDb::new("Test", context(env.clone()));
            assert!(db.init(path, &options));
            let mut status = Status::default();
            assert!(db.save(
                &vec![(b"TheKey".to_vec(), b"KeyValue".to_vec())],
                &Vec::new(),
                &mut status
            ));
        }
        assert!(env.corrupt_closed_db_for_testing(path));

        let mut db = LevelDb::new("Test", context(env.clone()));
        let status = db.init_with_destroy_on_corruption(path, &options, true);
        assert!(status.is_ok());
        let mut found = true;
        let mut value = Vec::new();
        let mut status = Status::default();
        assert!(db.get(b"TheKey", &mut found, &mut value, &mut status));
        assert!(!found);
        assert!(value.is_empty());
    }

    #[test]
    fn corrupt_database_stays_corrupt_without_destroy() {
        let env = Rc::new(MemoryEnv::default());
        let path = Path::new("/db");
        let options = Options {
            create_if_missing: true,
            ..Options::default()
        };
        let mut db = LevelDb::new("Test", context(env.clone()));
        assert!(db.init(path, &options));
        drop(db);
        assert!(env.corrupt_closed_db_for_testing(path));
        let mut db = LevelDb::new("Test", context(env.clone()));
        let status = db.init_with_destroy_on_corruption(path, &options, false);
        assert!(status.is_corruption());
        assert_eq!(status, Status::corruption("database is corrupt"));
        assert!(env.exists(path));
    }

    #[test]
    fn filtered_update_deletes_matching_keys_under_the_prefix() {
        let env = Rc::new(MemoryEnv::default());
        let mut db = LevelDb::new("Test", context(env));
        assert!(db.init(
            Path::new("/db"),
            &Options {
                create_if_missing: true,
                ..Options::default()
            }
        ));
        let mut status = Status::default();
        let all = vec![
            (b"p1".to_vec(), b"1".to_vec()),
            (b"p2".to_vec(), b"2".to_vec()),
            (b"q1".to_vec(), b"3".to_vec()),
        ];
        assert!(db.update_with_remove_filter(&all, None, &mut status));
        let everything = filter(|_| true);
        assert!(db.update_with_remove_filter_and_prefix(
            &Vec::new(),
            Some(&everything),
            b"p",
            &mut status
        ));
        let mut keys = KeyVector::new();
        assert!(db.load_keys(&mut keys));
        assert_eq!(keys, vec![b"q1".to_vec()]);
    }

    #[test]
    fn load_keys_and_entries_while_stops_at_the_controller() {
        let env = Rc::new(MemoryEnv::default());
        let mut db = LevelDb::new("Test", context(env));
        assert!(db.init(
            Path::new("/db"),
            &Options {
                create_if_missing: true,
                ..Options::default()
            }
        ));
        let mut status = Status::default();
        let saved = vec![
            (b"a".to_vec(), b"A".to_vec()),
            (b"b".to_vec(), b"B".to_vec()),
            (b"c".to_vec(), b"C".to_vec()),
            (b"d".to_vec(), b"D".to_vec()),
        ];
        assert!(db.save(&saved, &Vec::new(), &mut status));
        let until_c: KeyIteratorController = Rc::new(|key: &[u8]| {
            if key < b"c".as_slice() {
                KeyIteratorAction::LoadAndContinue
            } else if key == b"c".as_slice() {
                KeyIteratorAction::SkipAndContinue
            } else {
                KeyIteratorAction::LoadAndStop
            }
        });
        let mut out = KeyValueMap::new();
        assert!(db.load_keys_and_entries_while(&mut out, ReadOptions::default(), b"a", &until_c));
        let keys: BTreeSet<Vec<u8>> = out.keys().cloned().collect();
        assert_eq!(
            keys,
            BTreeSet::from([b"a".to_vec(), b"b".to_vec(), b"d".to_vec()])
        );
    }

    #[test]
    fn destroy_removes_the_directory_and_closes_the_database() {
        let env = Rc::new(MemoryEnv::default());
        let path = Path::new("/db");
        let mut db = LevelDb::new("Test", context(env.clone()));
        assert!(db.init(
            path,
            &Options {
                create_if_missing: true,
                ..Options::default()
            }
        ));
        assert!(env.exists(path));
        assert!(db.destroy().is_ok());
        assert!(!env.exists(path));
        let mut found = true;
        let mut status = Status::default();
        let mut entry = Vec::new();
        assert!(!db.get(b"a", &mut found, &mut entry, &mut status));
    }

    #[test]
    fn memory_database_works_without_a_directory() {
        let env = Rc::new(MemoryEnv::default());
        let mut db = LevelDb::new("Test", context(env.clone()));
        assert!(db.init(
            Path::new(""),
            &Options {
                create_if_missing: true,
                ..Options::default()
            }
        ));
        let mut values = ValueVector::new();
        assert!(db.load(&mut values));
        assert!(values.is_empty());
        let mut status = Status::default();
        assert!(db.save(
            &vec![(b"foo".to_vec(), b"bar".to_vec())],
            &Vec::new(),
            &mut status
        ));
        let mut second = ValueVector::new();
        assert!(db.load(&mut second));
        assert_eq!(second.len(), 1);
        // The in-memory database lives in its own environment, not the caller's.
        assert!(!env.exists(Path::new("")));
    }
}
