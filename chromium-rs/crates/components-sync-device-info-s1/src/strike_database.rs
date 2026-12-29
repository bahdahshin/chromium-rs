// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/strike_database/strike_database.h` and `.cc`.
//!
//! The persistent store is a [`ProtoDatabase`] supplied by the caller. It is
//! synchronous: each callback that C++ passes to the database runs before the
//! call returns.

use crate::strike_data::StrikeData;
use crate::strike_database_base::{StrikeDatabaseBase, KEY_DELIMINATOR};
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_feature_engagement_s1::keyed_service::KeyedService;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// `kStrikeDatabaseFileName`.
pub const STRIKE_DATABASE_FILE_NAME: &str = "AutofillStrikeDatabase";

/// `kMaxInitAttempts`.
const MAX_INIT_ATTEMPTS: i32 = 3;

/// The histogram for failed initialization attempts.
pub const INIT_FAILED_HISTOGRAM: &str = "Autofill.StrikeDatabase.StrikeDatabaseInitFailed";

/// `leveldb_proto::ProtoDbType`, with the one type that this database uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtoDbType {
    /// `STRIKE_DATABASE`.
    StrikeDatabase,
}

/// `leveldb_proto::ProtoDatabase<StrikeData>`. Each method returns what the
/// C++ callback receives. Keys are kept in order.
pub trait ProtoDatabase {
    /// `Init`. Returns whether the status is `kOK`.
    fn init(&mut self) -> bool;
    /// `LoadKeysAndEntries`. `None` when the load failed.
    fn load_keys_and_entries(&mut self) -> Option<BTreeMap<String, StrikeData>>;
    /// `GetEntry`. Returns the success flag and the entry, if there is one.
    fn get_entry(&mut self, key: &str) -> (bool, Option<StrikeData>);
    /// `LoadKeys`. Returns the success flag and the keys.
    fn load_keys(&mut self) -> (bool, Vec<String>);
    /// `UpdateEntries`. Returns the success flag.
    fn update_entries(
        &mut self,
        entries_to_save: Vec<(String, StrikeData)>,
        keys_to_remove: Vec<String>,
    ) -> bool;
    /// `UpdateEntriesWithRemoveFilter`: removes every stored key for which
    /// `filter` returns true, and saves `entries_to_save`. Returns the success
    /// flag.
    fn update_entries_with_remove_filter(
        &mut self,
        entries_to_save: Vec<(String, StrikeData)>,
        filter: &dyn Fn(&str) -> bool,
    ) -> bool;
}

/// `leveldb_proto::ProtoDatabaseProvider`, as far as the strike database uses it.
pub trait ProtoDatabaseProvider {
    /// `GetDB<StrikeData>`: a database stored at `path`.
    fn get_db(&self, db_type: ProtoDbType, path: &Path) -> Box<dyn ProtoDatabase>;
}

/// `base::Time::Now()`, from the system clock.
#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(since_unix)
    }

    fn now_ticks(&self) -> chromium_base::time::TimeTicks {
        // Measured from the first call, which is enough for ordering.
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let start = START.get_or_init(Instant::now);
        let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        chromium_base::time::TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// `strike_database::StrikeDatabase`. Manages the strikes of all projects.
///
/// The C++ class is a singleton that the integrators use. Here the owner holds
/// it and passes `&mut` to its users.
pub struct StrikeDatabase {
    /// The persistent database. `None` only for the test constructor.
    db: Option<Box<dyn ProtoDatabase>>,
    /// Cached entries, in key order as in `std::map`.
    strike_map_cache: BTreeMap<String, StrikeData>,
    /// Whether the database was initialized and the entries were loaded.
    database_initialized: bool,
    /// Number of attempts at initializing the database.
    num_init_attempts: i32,
    histograms: Histograms,
    clock: Box<dyn Clock>,
}

impl KeyedService for StrikeDatabase {}

impl StrikeDatabase {
    /// `StrikeDatabase(db_provider, profile_path)`: opens the database at
    /// `profile_path/AutofillStrikeDatabase` and initializes it, retrying up to
    /// three times. Failed attempts are recorded in `histograms`.
    pub fn new(
        db_provider: &dyn ProtoDatabaseProvider,
        profile_path: &Path,
        histograms: Histograms,
        clock: Box<dyn Clock>,
    ) -> Self {
        let strike_database_path: PathBuf = profile_path.join(STRIKE_DATABASE_FILE_NAME);
        let mut this = Self {
            db: Some(db_provider.get_db(ProtoDbType::StrikeDatabase, &strike_database_path)),
            strike_map_cache: BTreeMap::new(),
            database_initialized: false,
            num_init_attempts: 0,
            histograms,
            clock,
        };
        let success = this.init_db();
        this.on_database_init(success);
        this
    }

    /// `StrikeDatabase()`: the test constructor, which has no database and is
    /// never initialized.
    pub fn without_database(histograms: Histograms, clock: Box<dyn Clock>) -> Self {
        Self {
            db: None,
            strike_map_cache: BTreeMap::new(),
            database_initialized: false,
            num_init_attempts: 0,
            histograms,
            clock,
        }
    }

    /// The `Init` call of the database. Without a database this is a failure.
    fn init_db(&mut self) -> bool {
        self.db.as_mut().is_some_and(|db| db.init())
    }

    /// `OnDatabaseInit`. Retries the initialization in the same way as the C++
    /// callback chain does.
    fn on_database_init(&mut self, mut success: bool) {
        loop {
            self.database_initialized = success;
            if !success {
                self.histograms
                    .record(INIT_FAILED_HISTOGRAM, i64::from(self.num_init_attempts));
                if self.num_init_attempts < MAX_INIT_ATTEMPTS {
                    self.num_init_attempts += 1;
                    success = self.init_db();
                    continue;
                }
                return;
            }
            let loaded = self.db.as_mut().and_then(|db| db.load_keys_and_entries());
            self.on_database_load_keys_and_entries(loaded);
            return;
        }
    }

    /// `OnDatabaseLoadKeysAndEntries`. Existing cache entries are kept, as with
    /// `std::map::insert`.
    fn on_database_load_keys_and_entries(&mut self, entries: Option<BTreeMap<String, StrikeData>>) {
        match entries {
            None => self.database_initialized = false,
            Some(entries) => {
                for (key, data) in entries {
                    self.strike_map_cache.entry(key).or_insert(data);
                }
            }
        }
    }

    /// `GetProtoStrikes`. Passes the strike count to `outer_callback`, or 0 when
    /// the database is not initialized or the read fails.
    pub fn get_proto_strikes(&mut self, key: &str, outer_callback: &mut dyn FnMut(i32)) {
        if !self.database_initialized {
            outer_callback(0);
            return;
        }
        self.get_proto_strike_data(key, &mut |success, data| {
            on_get_proto_strikes(outer_callback, success, data);
        });
    }

    /// `ClearAllProtoStrikes`: removes all database entries.
    pub fn clear_all_proto_strikes(&mut self, outer_callback: &mut dyn FnMut(bool)) {
        if !self.database_initialized {
            outer_callback(false);
            return;
        }
        // For deleting all, the filter always returns true.
        let success = self
            .db
            .as_mut()
            .is_some_and(|db| db.update_entries_with_remove_filter(Vec::new(), &|_| true));
        outer_callback(success);
    }

    /// `ClearAllProtoStrikesForKeys`.
    pub fn clear_all_proto_strikes_for_keys(
        &mut self,
        keys: &[String],
        outer_callback: &mut dyn FnMut(bool),
    ) {
        if !self.database_initialized {
            outer_callback(false);
            return;
        }
        let success = self
            .db
            .as_mut()
            .is_some_and(|db| db.update_entries(Vec::new(), keys.to_vec()));
        outer_callback(success);
    }

    /// `ClearAllProtoStrikesForKey`.
    pub fn clear_all_proto_strikes_for_key(
        &mut self,
        key: &str,
        outer_callback: &mut dyn FnMut(bool),
    ) {
        let keys_to_delete = [key.to_owned()];
        self.clear_all_proto_strikes_for_keys(&keys_to_delete, outer_callback);
    }

    /// `GetProtoStrikeData`. Passes the success flag and the entry to `callback`.
    pub fn get_proto_strike_data(
        &mut self,
        key: &str,
        callback: &mut dyn FnMut(bool, Option<StrikeData>),
    ) {
        if !self.database_initialized {
            callback(false, None);
            return;
        }
        let (success, data) = match self.db.as_mut() {
            Some(db) => db.get_entry(key),
            None => (false, None),
        };
        callback(success, data);
    }

    /// `SetProtoStrikeData`. Passes the success flag to `callback`.
    pub fn set_proto_strike_data(
        &mut self,
        key: &str,
        strike_data: &StrikeData,
        callback: &mut dyn FnMut(bool),
    ) {
        if !self.database_initialized {
            callback(false);
            return;
        }
        let entries = vec![(key.to_owned(), *strike_data)];
        let success = self
            .db
            .as_mut()
            .is_some_and(|db| db.update_entries(entries, Vec::new()));
        callback(success);
    }

    /// `LoadKeys`, for tests. Passes the success flag and the keys to `callback`.
    pub fn load_keys(&mut self, callback: &mut dyn FnMut(bool, Vec<String>)) {
        let (success, keys) = match self.db.as_mut() {
            Some(db) => db.load_keys(),
            None => (false, Vec::new()),
        };
        callback(success, keys);
    }

    /// `UpdateCache`: sets the entry for `key` to `data`.
    pub fn update_cache(&mut self, key: &str, data: &StrikeData) {
        self.strike_map_cache.insert(key.to_owned(), *data);
    }
}

/// `OnGetProtoStrikes`: passes the count, or 0 if the read failed or there is
/// no entry.
fn on_get_proto_strikes(
    callback: &mut dyn FnMut(i32),
    success: bool,
    strike_data: Option<StrikeData>,
) {
    match (success, strike_data) {
        (true, Some(data)) => callback(data.num_strikes),
        _ => callback(0),
    }
}

impl StrikeDatabaseBase for StrikeDatabase {
    fn add_strikes(&mut self, strikes_increase: i32, key: &str) -> i32 {
        debug_assert!(strikes_increase > 0);
        let num_strikes = match self.strike_map_cache.get(key) {
            Some(data) => data.num_strikes.saturating_add(strikes_increase),
            None => strikes_increase,
        };
        self.set_strike_data(key, num_strikes);
        num_strikes
    }

    fn remove_strikes(&mut self, strikes_decrease: i32, key: &str) -> i32 {
        let num_strikes = self
            .get_strikes(key)
            .saturating_sub(strikes_decrease)
            .max(0);
        self.set_strike_data(key, num_strikes);
        num_strikes
    }

    fn get_strikes(&mut self, key: &str) -> i32 {
        self.strike_map_cache
            .get(key)
            .map_or(0, |data| data.num_strikes)
    }

    fn clear_strikes(&mut self, key: &str) {
        self.strike_map_cache.remove(key);
        self.clear_all_proto_strikes_for_key(key, &mut |_| {});
    }

    fn get_all_strike_keys_for_project(&mut self, project_prefix: &str) -> Vec<String> {
        self.strike_map_cache
            .keys()
            .filter(|key| key.starts_with(project_prefix))
            .cloned()
            .collect()
    }

    fn clear_strikes_for_keys(&mut self, keys_to_remove: &[String]) {
        for key in keys_to_remove {
            self.strike_map_cache.remove(key);
        }
        self.clear_all_proto_strikes_for_keys(keys_to_remove, &mut |_| {});
    }

    fn clear_all_strikes_for_project(&mut self, project_prefix: &str) {
        let keys = self.get_all_strike_keys_for_project(project_prefix);
        self.clear_strikes_for_keys(&keys);
    }

    fn clear_all_strikes(&mut self) {
        self.strike_map_cache.clear();
        self.clear_all_proto_strikes(&mut |_| {});
    }

    fn get_prefix_from_key(&self, key: &str) -> String {
        match key.find(KEY_DELIMINATOR) {
            Some(index) => key.get(..index).unwrap_or(key).to_owned(),
            None => key.to_owned(),
        }
    }

    fn set_strike_data(&mut self, key: &str, num_strikes: i32) {
        if num_strikes == 0 {
            self.clear_strikes(key);
            return;
        }
        let data = StrikeData {
            num_strikes,
            last_update_timestamp: self.clock.now().since_origin().in_micros(),
        };
        self.update_cache(key, &data);
        self.set_proto_strike_data(key, &data, &mut |_| {});
    }

    fn get_last_updated_timestamp(&mut self, key: &str) -> Time {
        match self.strike_map_cache.get(key) {
            Some(data) => Time::from_origin(TimeDelta::from_micros(data.last_update_timestamp)),
            None => Time::default(),
        }
    }

    fn get_strike_cache(&mut self) -> &mut BTreeMap<String, StrikeData> {
        &mut self.strike_map_cache
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Store = Rc<RefCell<BTreeMap<String, StrikeData>>>;

    /// An in-memory stand-in for the leveldb database.
    struct MemoryProtoDatabase(Store);

    impl ProtoDatabase for MemoryProtoDatabase {
        fn init(&mut self) -> bool {
            true
        }
        fn load_keys_and_entries(&mut self) -> Option<BTreeMap<String, StrikeData>> {
            Some(self.0.borrow().clone())
        }
        fn get_entry(&mut self, key: &str) -> (bool, Option<StrikeData>) {
            (true, self.0.borrow().get(key).copied())
        }
        fn load_keys(&mut self) -> (bool, Vec<String>) {
            (true, self.0.borrow().keys().cloned().collect())
        }
        fn update_entries(
            &mut self,
            entries_to_save: Vec<(String, StrikeData)>,
            keys_to_remove: Vec<String>,
        ) -> bool {
            let mut store = self.0.borrow_mut();
            for key in keys_to_remove {
                store.remove(&key);
            }
            store.extend(entries_to_save);
            true
        }
        fn update_entries_with_remove_filter(
            &mut self,
            entries_to_save: Vec<(String, StrikeData)>,
            filter: &dyn Fn(&str) -> bool,
        ) -> bool {
            let mut store = self.0.borrow_mut();
            store.retain(|key, _| !filter(key));
            store.extend(entries_to_save);
            true
        }
    }

    /// A provider that always hands out the same in-memory store.
    struct MemoryProvider(Store);

    impl ProtoDatabaseProvider for MemoryProvider {
        fn get_db(&self, _db_type: ProtoDbType, _path: &Path) -> Box<dyn ProtoDatabase> {
            Box::new(MemoryProtoDatabase(Rc::clone(&self.0)))
        }
    }

    struct Fixture {
        store: Store,
        clock: TestClock,
        db: StrikeDatabase,
    }

    /// The test constructor of C++ with a database that is already initialized.
    fn fixture() -> Fixture {
        let store: Store = Rc::new(RefCell::new(BTreeMap::new()));
        let clock = TestClock::default();
        let mut db =
            StrikeDatabase::without_database(Histograms::default(), Box::new(clock.clone()));
        db.db = Some(Box::new(MemoryProtoDatabase(Rc::clone(&store))));
        db.database_initialized = true;
        Fixture { store, clock, db }
    }

    fn get_proto_strikes(db: &mut StrikeDatabase, key: &str) -> i32 {
        let mut result = -1;
        db.get_proto_strikes(key, &mut |n| result = n);
        result
    }

    fn clear_all_proto_strikes_for_key(db: &mut StrikeDatabase, key: &str) {
        db.clear_all_proto_strikes_for_key(key, &mut |_| {});
    }

    fn add_proto_entries(f: &Fixture, entries: &[(&str, i32)]) {
        let mut store = f.store.borrow_mut();
        for (key, num) in entries {
            store.insert(
                (*key).to_owned(),
                StrikeData {
                    num_strikes: *num,
                    last_update_timestamp: 0,
                },
            );
        }
    }

    #[test]
    fn get_strikes_for_missing_key_test() {
        let mut f = fixture();
        assert_eq!(0, get_proto_strikes(&mut f.db, "12345"));
    }

    #[test]
    fn get_strike_for_non_zero_strikes_test() {
        let mut f = fixture();
        add_proto_entries(&f, &[("12345", 3)]);
        assert_eq!(3, get_proto_strikes(&mut f.db, "12345"));
    }

    #[test]
    fn clear_strikes_for_missing_key_test() {
        let mut f = fixture();
        clear_all_proto_strikes_for_key(&mut f.db, "12345");
        assert_eq!(0, get_proto_strikes(&mut f.db, "12345"));
    }

    #[test]
    fn clear_strikes_for_non_zero_strikes_test() {
        let mut f = fixture();
        add_proto_entries(&f, &[("12345", 3)]);
        assert_eq!(3, get_proto_strikes(&mut f.db, "12345"));
        clear_all_proto_strikes_for_key(&mut f.db, "12345");
        assert_eq!(0, get_proto_strikes(&mut f.db, "12345"));
    }

    #[test]
    fn clear_strikes_for_multiple_non_zero_strikes_test() {
        let mut f = fixture();
        add_proto_entries(&f, &[("12345", 3), ("67890", 3), ("99000", 3)]);
        assert_eq!(3, get_proto_strikes(&mut f.db, "12345"));
        assert_eq!(3, get_proto_strikes(&mut f.db, "67890"));
        assert_eq!(3, get_proto_strikes(&mut f.db, "99000"));
        let keys = vec!["12345".to_owned(), "67890".to_owned()];
        f.db.clear_all_proto_strikes_for_keys(&keys, &mut |_| {});
        assert_eq!(0, get_proto_strikes(&mut f.db, "12345"));
        assert_eq!(0, get_proto_strikes(&mut f.db, "67890"));
        // The strikes for the third key should not have been reset.
        assert_eq!(3, get_proto_strikes(&mut f.db, "99000"));
    }

    #[test]
    fn clear_strikes_for_multiple_non_zero_strikes_entries_test() {
        let mut f = fixture();
        add_proto_entries(&f, &[("12345", 3), ("13579", 5)]);
        assert_eq!(3, get_proto_strikes(&mut f.db, "12345"));
        assert_eq!(5, get_proto_strikes(&mut f.db, "13579"));
        clear_all_proto_strikes_for_key(&mut f.db, "12345");
        assert_eq!(0, get_proto_strikes(&mut f.db, "12345"));
        assert_eq!(5, get_proto_strikes(&mut f.db, "13579"));
    }

    #[test]
    fn clear_all_proto_strikes_test() {
        let mut f = fixture();
        add_proto_entries(&f, &[("12345", 3), ("13579", 5)]);
        assert_eq!(3, get_proto_strikes(&mut f.db, "12345"));
        assert_eq!(5, get_proto_strikes(&mut f.db, "13579"));
        f.db.clear_all_proto_strikes(&mut |_| {});
        assert_eq!(0, get_proto_strikes(&mut f.db, "12345"));
        assert_eq!(0, get_proto_strikes(&mut f.db, "13579"));
    }

    #[test]
    fn get_all_strike_keys_for_project() {
        let mut f = fixture();
        f.db.add_strikes(1, "project_12345");
        f.db.add_strikes(2, "project_13579");
        f.db.add_strikes(2, "otherproject_13579");
        assert_eq!(
            vec!["project_12345".to_owned(), "project_13579".to_owned()],
            f.db.get_all_strike_keys_for_project("project")
        );
        assert_eq!(
            vec!["otherproject_13579".to_owned()],
            f.db.get_all_strike_keys_for_project("otherproject")
        );
        f.db.clear_all_proto_strikes(&mut |_| {});
    }

    #[test]
    fn clear_strikes_for_keys() {
        let mut f = fixture();
        f.db.add_strikes(1, "project_12345");
        f.db.add_strikes(2, "project_13579");
        f.db.add_strikes(2, "otherproject_13579");
        f.db.clear_strikes_for_keys(&["project_12345".to_owned(), "project_13579".to_owned()]);
        assert!(f.db.get_all_strike_keys_for_project("project").is_empty());
        assert_eq!(
            vec!["otherproject_13579".to_owned()],
            f.db.get_all_strike_keys_for_project("otherproject")
        );
        f.db.clear_all_proto_strikes(&mut |_| {});
    }

    #[test]
    fn last_update_timestamp() {
        let mut f = fixture();
        f.db.add_strikes(1, "fake key");
        let strike_added_timestamp = f.db.get_last_updated_timestamp("fake key");
        assert!(!strike_added_timestamp.is_null());
        f.clock.advance(TimeDelta::from_micros(5));
        f.db.add_strikes(1, "fake key");
        assert!(strike_added_timestamp < f.db.get_last_updated_timestamp("fake key"));
        f.db.clear_all_proto_strikes(&mut |_| {});
    }

    #[test]
    fn add_remove_and_prefix() {
        let mut f = fixture();
        assert_eq!(1, f.db.add_strikes(1, "a__b"));
        assert_eq!(3, f.db.add_strikes(2, "a__b"));
        assert_eq!(2, f.db.remove_strikes(1, "a__b"));
        assert_eq!(0, f.db.remove_strikes(10, "a__b"));
        assert_eq!(0, f.db.get_strikes("a__b"));
        assert_eq!("a", f.db.get_prefix_from_key("a__b"));
        assert_eq!("nodelim", f.db.get_prefix_from_key("nodelim"));
    }

    #[test]
    fn uninitialized_database_keeps_cache_only() {
        let mut f = fixture();
        f.db.database_initialized = false;
        f.db.set_strike_data("k__1", 2);
        assert_eq!(2, f.db.get_strikes("k__1"));
        assert!(f.store.borrow().is_empty());
        assert_eq!(0, get_proto_strikes(&mut f.db, "k__1"));
    }

    #[test]
    fn init_failure_retries_and_records_histogram() {
        struct FailingDb {
            attempts: Rc<RefCell<i32>>,
        }
        impl ProtoDatabase for FailingDb {
            fn init(&mut self) -> bool {
                *self.attempts.borrow_mut() += 1;
                false
            }
            fn load_keys_and_entries(&mut self) -> Option<BTreeMap<String, StrikeData>> {
                None
            }
            fn get_entry(&mut self, _key: &str) -> (bool, Option<StrikeData>) {
                (false, None)
            }
            fn load_keys(&mut self) -> (bool, Vec<String>) {
                (false, Vec::new())
            }
            fn update_entries(&mut self, _s: Vec<(String, StrikeData)>, _r: Vec<String>) -> bool {
                false
            }
            fn update_entries_with_remove_filter(
                &mut self,
                _s: Vec<(String, StrikeData)>,
                _f: &dyn Fn(&str) -> bool,
            ) -> bool {
                false
            }
        }
        struct FailingProvider(Rc<RefCell<i32>>);
        impl ProtoDatabaseProvider for FailingProvider {
            fn get_db(&self, _t: ProtoDbType, _p: &Path) -> Box<dyn ProtoDatabase> {
                Box::new(FailingDb {
                    attempts: Rc::clone(&self.0),
                })
            }
        }
        let attempts = Rc::new(RefCell::new(0));
        let histograms = Histograms::default();
        let db = StrikeDatabase::new(
            &FailingProvider(Rc::clone(&attempts)),
            Path::new("/unused"),
            histograms.clone(),
            Box::new(SystemClock),
        );
        // One initial attempt and three retries, as with kMaxInitAttempts.
        assert_eq!(4, *attempts.borrow());
        assert!(!db.database_initialized);
        assert_eq!(vec![0, 1, 2, 3], histograms.samples(INIT_FAILED_HISTOGRAM));
    }

    #[test]
    fn load_keeps_existing_cache_entries() {
        let store: Store = Rc::new(RefCell::new(BTreeMap::new()));
        store.borrow_mut().insert(
            "k__1".to_owned(),
            StrikeData {
                num_strikes: 9,
                last_update_timestamp: 1,
            },
        );
        let mut db = StrikeDatabase::new(
            &MemoryProvider(Rc::clone(&store)),
            Path::new("/unused"),
            Histograms::default(),
            Box::new(SystemClock),
        );
        assert!(db.database_initialized);
        db.update_cache(
            "k__1",
            &StrikeData {
                num_strikes: 4,
                last_update_timestamp: 2,
            },
        );
        assert_eq!(4, db.get_strikes("k__1"));
        assert_eq!(9, store.borrow().get("k__1").map_or(0, |d| d.num_strikes));
    }
}
