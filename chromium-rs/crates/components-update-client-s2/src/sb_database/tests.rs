// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `components/safe_browsing/core/browser/db/sb_database_unittest.cc`
//! that do not run a real store.
//!
//! The C++ `FakeV4Store` and `FakeV5Store` derive from the real stores and
//! override only `GetMatchingHashPrefix` and `HasValidData`. [`FakeStore`] does
//! the same with the [`SbStore`] trait, and the real store is not used. The
//! other tests of the C++ file apply updates, verify checksums or read files
//! through the real stores, which no crate has, so they are not ported.

use super::*;
use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TestClock;
use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    PlatformType, ThreatEntryType, ThreatType,
};
use components_safe_browsing_s2::features::LOCAL_LISTS_USE_S_BV5;
use components_safe_browsing_s4::sb_protocol_manager_util::{
    HashPrefixStr, ListInfo, SbThreatType,
};
use components_safe_browsing_s6::sb_store::{
    SbStore, SbStoreBase, SbStoreDeleter, SbUpdateResponse,
};
use std::cell::Cell;
use std::collections::HashSet;

/// Whether each store matches, by store path. A store that is not in the map
/// takes the default of its factory. The test changes it while the database is
/// alive, as `set_hash_prefix_matches` does in C++.
type MatchControl = Rc<RefCell<HashMap<PathBuf, bool>>>;

/// A store that matches a full hash when its control says so, and has valid
/// data. The C++ fakes override the same two methods of the real store.
struct FakeStore {
    base: SbStoreBase,
    matches: MatchControl,
    default_matches: bool,
}

impl SbStore for FakeStore {
    fn base(&self) -> &SbStoreBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SbStoreBase {
        &mut self.base
    }

    fn has_valid_data(&mut self) -> bool {
        true
    }

    fn get_paths_in_use(&self) -> Vec<PathBuf> {
        vec![self.base.store_path.clone()]
    }

    fn reset(&mut self) {}

    fn verify_checksum(&mut self) -> bool {
        true
    }

    /// Not used by the ported tests. The update is dropped with its callback,
    /// so the database never gets this store's update.
    fn apply_update(
        &mut self,
        _response: Box<SbUpdateResponse>,
        _runner: Rc<dyn SequencedTaskRunner>,
        _callback: UpdatedStoreReadyCallback,
    ) {
    }

    fn get_matching_hash_prefix(&mut self, full_hash: &[u8]) -> HashPrefixStr {
        let matches = self
            .matches
            .borrow()
            .get(&self.base.store_path)
            .copied()
            .unwrap_or(self.default_matches);
        if matches {
            full_hash.to_vec()
        } else {
            HashPrefixStr::new()
        }
    }

    fn get_store_state(&self) -> &str {
        ""
    }

    fn get_metric_prefix(&self) -> String {
        "SafeBrowsing.V4Store".to_string()
    }
}

/// `FakeV4StoreFactory` and `FakeV5StoreFactory`: the same fake for both.
struct FakeStoreFactory {
    matches: MatchControl,
    default_matches: bool,
}

impl SbStoreFactory for FakeStoreFactory {
    fn create_store(
        &self,
        db_task_runner: Rc<dyn SequencedTaskRunner>,
        base_path: &Path,
        list_info: &ListInfo,
    ) -> SbStorePtr {
        let store_path = base_path.join(list_info.filename());
        let store = FakeStore {
            base: SbStoreBase::new(db_task_runner.clone(), &store_path, 0),
            matches: self.matches.clone(),
            default_matches: self.default_matches,
        };
        SbStorePtr::new(Box::new(store), SbStoreDeleter::new(db_task_runner))
    }
}

/// A temporary directory, deleted when the test ends.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        components_zucchini_s2::utils::delete_path_recursively(&self.0);
    }
}

/// The fixture: the two sequences, the clock and the features.
struct Harness {
    _temp: TempDir,
    database_dirname: PathBuf,
    db_queue: TaskQueue,
    ui_queue: TaskQueue,
    clock: TestClock,
    features: FeatureList,
    matches: MatchControl,
    use_v5: bool,
}

impl Harness {
    fn new(use_v5: bool, delete_unused_stores: bool) -> Self {
        let temp_path = components_zucchini_s2::utils::create_temp_directory("sb_database_test")
            .unwrap_or_default();
        let mut features = FeatureList::default();
        features.set_enabled(&LOCAL_LISTS_USE_S_BV5, use_v5);
        features.set_enabled(&SAFE_BROWSING_DELETE_UNUSED_STORES, delete_unused_stores);
        Self {
            database_dirname: temp_path.join("SBDatabaseTest"),
            _temp: TempDir(temp_path),
            db_queue: TaskQueue::default(),
            ui_queue: TaskQueue::default(),
            clock: TestClock::default(),
            features,
            matches: MatchControl::default(),
            use_v5,
        }
    }

    /// Registers the fake store factory, as `RegisterFactory` does.
    fn register_factory(&self, hash_prefix_matches: bool) {
        register_store_factory_for_test(Some(Box::new(FakeStoreFactory {
            matches: self.matches.clone(),
            default_matches: hash_prefix_matches,
        })));
    }

    fn env(&self) -> SbDatabaseEnv {
        SbDatabaseEnv {
            db_task_runner: Rc::new(self.db_queue.clone()),
            callback_task_runner: Rc::new(self.ui_queue.clone()),
            clock: Rc::new(self.clock.clone()),
            features: self.features.clone(),
            v4_store_factory: Rc::new(FakeStoreFactory {
                matches: self.matches.clone(),
                default_matches: false,
            }),
            v5_store_factory: Rc::new(FakeStoreFactory {
                matches: self.matches.clone(),
                default_matches: false,
            }),
        }
    }

    /// Runs the tasks of both sequences until neither has any left.
    fn run_all(&self) {
        for _ in 0..16 {
            self.db_queue.run_until_idle();
            self.ui_queue.run_until_idle();
            if self.db_queue.pending_count() == 0 && self.ui_queue.pending_count() == 0 {
                return;
            }
        }
    }

    /// The two lists of the test, and their store paths. The V4 identifiers
    /// are the Windows and Linux malware lists, and the V5 ones are the
    /// malware and phishing lists.
    fn setup_list_infos(&self) -> (ListInfos, Vec<ListIdentifier>, Vec<PathBuf>) {
        let mut list_infos = ListInfos::new();
        let mut identifiers = Vec::new();
        let mut paths = Vec::new();
        if self.use_v5 {
            let malware = ListIdentifier::new_v5(&self.features, SbThreatType::UrlMalware);
            let phishing = ListIdentifier::new_v5(&self.features, SbThreatType::UrlPhishing);
            list_infos.push(ListInfo::new(
                &self.features,
                true,
                "win_url_malware",
                malware,
                SbThreatType::UrlMalware,
            ));
            identifiers.push(malware);
            paths.push(self.database_dirname.join("win_url_malware_v5.store"));
            list_infos.push(ListInfo::new(
                &self.features,
                true,
                "linux_url_malware",
                phishing,
                SbThreatType::UrlPhishing,
            ));
            identifiers.push(phishing);
            paths.push(self.database_dirname.join("linux_url_malware_v5.store"));
        } else {
            let win = ListIdentifier::new_v4(
                &self.features,
                PlatformType::WINDOWS_PLATFORM,
                ThreatEntryType::URL,
                ThreatType::MALWARE_THREAT,
            );
            let linux = ListIdentifier::new_v4(
                &self.features,
                PlatformType::LINUX_PLATFORM,
                ThreatEntryType::URL,
                ThreatType::MALWARE_THREAT,
            );
            list_infos.push(ListInfo::new(
                &self.features,
                true,
                "win_url_malware",
                win,
                SbThreatType::UrlMalware,
            ));
            identifiers.push(win);
            paths.push(self.database_dirname.join("win_url_malware.store"));
            list_infos.push(ListInfo::new(
                &self.features,
                true,
                "linux_url_malware",
                linux,
                SbThreatType::UrlMalware,
            ));
            identifiers.push(linux);
            paths.push(self.database_dirname.join("linux_url_malware.store"));
        }
        (list_infos, identifiers, paths)
    }

    /// `WaitForSBDatabaseReady`: creates the database with `list_infos`, and
    /// checks the store paths and identifiers that it made.
    fn create_database(
        &self,
        list_infos: &ListInfos,
        expected_identifiers: &[ListIdentifier],
        expected_paths: &[PathBuf],
    ) -> Rc<RefCell<SbDatabase>> {
        let slot: Rc<RefCell<Option<Rc<RefCell<SbDatabase>>>>> = Rc::new(RefCell::new(None));
        let ready = slot.clone();
        SbDatabase::create(
            self.env(),
            &self.database_dirname,
            list_infos,
            Box::new(move |db| {
                *ready.borrow_mut() = Some(db);
            }),
        );
        // The callback runs on the callback sequence, not before the database
        // sequence has run.
        assert!(slot.borrow().is_none());
        self.run_all();
        let db = slot.borrow_mut().take();
        let Some(db) = db else {
            panic!("the database was not created");
        };
        {
            let guard = db.borrow();
            assert_eq!(expected_paths.len(), guard.store_map.len());
            assert_eq!(expected_identifiers.len(), guard.store_map.len());
            for (identifier, path) in expected_identifiers.iter().zip(expected_paths) {
                let Some(store) = guard.store_map.get(identifier) else {
                    panic!("no store for an expected identifier");
                };
                assert_eq!(path.as_path(), store.store_path());
            }
        }
        db
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        register_store_factory_for_test(None);
    }
}

/// Runs `body` with the V4 and then the V5 stores, as the parameterized C++
/// tests do.
fn for_each_store_version(mut body: impl FnMut(bool)) {
    body(false);
    body(true);
}

fn all_identifiers(identifiers: &[ListIdentifier]) -> StoresToCheck {
    identifiers.iter().copied().collect::<HashSet<_>>()
}

/// Runs one lookup of "anything" and returns the result.
fn lookup_anything(
    h: &Harness,
    db: &Rc<RefCell<SbDatabase>>,
    stores: &StoresToCheck,
    reply: Option<Rc<dyn SequencedTaskRunner>>,
) -> Option<DbLookupResult> {
    let slot: Rc<RefCell<Option<DbLookupResult>>> = Rc::new(RefCell::new(None));
    let out = slot.clone();
    db.borrow_mut().get_stores_matching_full_hash(
        &[b"anything".to_vec()],
        stores,
        Box::new(move |result| {
            *out.borrow_mut() = Some(result);
        }),
        reply,
    );
    h.run_all();
    let result = slot.borrow_mut().take();
    result
}

#[test]
fn test_setup_database_with_fake_stores() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        h.create_database(&list_infos, &identifiers, &paths);
    });
}

#[test]
fn test_all_stores_match_full_hash() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let stores_to_check = all_identifiers(&identifiers[..2]);
        let result = lookup_anything(&h, &db, &stores_to_check, None);
        let Some(result) = result else {
            panic!("no result");
        };
        let matches = result
            .results
            .get(b"anything".as_slice())
            .cloned()
            .unwrap_or_default();
        assert_eq!(2, matches.len());
        let found: StoresToCheck = matches.iter().map(|m| m.list_id).collect();
        assert_eq!(stores_to_check, found);
    });
}

// When `reply_task_runner` is given, the callback is posted onto it instead of
// the caller's sequence.
#[test]
fn test_get_stores_matching_full_hash_reply_task_runner() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let reply_queue = TaskQueue::default();
        let reply: Rc<dyn SequencedTaskRunner> = Rc::new(reply_queue.clone());
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        let stores_to_check = all_identifiers(&identifiers[..2]);
        db.borrow_mut().get_stores_matching_full_hash(
            &[b"anything".to_vec()],
            &stores_to_check,
            Box::new(move |result| {
                flag.set(true);
                let matches = result
                    .results
                    .get(b"anything".as_slice())
                    .map_or(0, Vec::len);
                assert_eq!(2, matches);
            }),
            Some(reply),
        );

        h.db_queue.run_until_idle();
        assert!(!called.get());
        assert!(reply_queue.pending_count() > 0);

        reply_queue.run_until_idle();
        assert!(called.get());
        drop(db);
        h.db_queue.run_until_idle();
    });
}

#[test]
fn test_no_store_matches_full_hash() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(false);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let result = lookup_anything(&h, &db, &all_identifiers(&identifiers[..2]), None);
        let Some(result) = result else {
            panic!("no result");
        };
        let matches = result.results.get(b"anything".as_slice());
        assert!(matches.is_none_or(Vec::is_empty));
    });
}

#[test]
fn test_some_stores_match_full_hash() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(false);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        // Only the store of `identifiers[0]` matches the full hash.
        h.matches.borrow_mut().insert(paths[0].clone(), true);

        let result = lookup_anything(&h, &db, &all_identifiers(&identifiers[..2]), None);
        let Some(result) = result else {
            panic!("no result");
        };
        let matches = result
            .results
            .get(b"anything".as_slice())
            .cloned()
            .unwrap_or_default();
        assert_eq!(1, matches.len());
        let Some(first) = matches.first() else {
            panic!("no match");
        };
        assert_eq!(first.list_id, identifiers[0]);
        assert!(!first.hash_prefix.is_empty());
    });
}

// Only the stores in `StoresToCheck` are looked at.
#[test]
fn test_some_stores_match_full_hash_because_of_stores_to_check() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let stores_to_check = all_identifiers(&identifiers[1..2]);
        let result = lookup_anything(&h, &db, &stores_to_check, None);
        let Some(result) = result else {
            panic!("no result");
        };
        let matches = result
            .results
            .get(b"anything".as_slice())
            .cloned()
            .unwrap_or_default();
        assert_eq!(1, matches.len());
        let Some(first) = matches.first() else {
            panic!("no match");
        };
        assert_eq!(first.list_id, identifiers[1]);
        assert!(!first.hash_prefix.is_empty());
    });
}

#[test]
fn test_stores_available() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(false);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        // Not a list of this database.
        let bogus_id = if use_v5 {
            ListIdentifier::new_v5(&h.features, SbThreatType::UrlClientSidePhishing)
        } else {
            ListIdentifier::new_v4(
                &h.features,
                PlatformType::LINUX_PLATFORM,
                ThreatEntryType::CHROME_EXTENSION,
                ThreatType::CSD_ALLOWLIST,
            )
        };
        let both = all_identifiers(&identifiers[..2]);
        let second = all_identifiers(&identifiers[1..2]);
        let with_bogus = all_identifiers(&[identifiers[1], bogus_id]);
        let only_bogus = all_identifiers(&[bogus_id]);

        let mut db = db.borrow_mut();
        assert!(db.are_all_stores_available(&both));
        assert!(db.are_any_stores_available(&both));
        assert!(db.are_all_stores_available(&second));
        assert!(db.are_any_stores_available(&second));
        assert!(!db.are_all_stores_available(&with_bogus));
        assert!(db.are_any_stores_available(&with_bogus));
        assert!(!db.are_all_stores_available(&only_bogus));
    });
}

#[test]
fn test_list_info_v4_mode_properties() {
    let mut features = FeatureList::default();
    features.set_enabled(&LOCAL_LISTS_USE_S_BV5, false);
    let id = ListIdentifier::new_v4(
        &features,
        PlatformType::WINDOWS_PLATFORM,
        ThreatEntryType::URL,
        ThreatType::MALWARE_THREAT,
    );
    let list_info = ListInfo::new(&features, true, "UrlMalware", id, SbThreatType::UrlMalware);

    assert_eq!("UrlMalware.store", list_info.filename());
    assert_eq!("UrlMalware.store", list_info.v4_filename());
    assert_eq!(Some(4), list_info.v5_prefix_size());
}

#[test]
fn test_list_info_v5_mode_properties() {
    let mut features = FeatureList::default();
    features.set_enabled(&LOCAL_LISTS_USE_S_BV5, true);
    let id = ListIdentifier::new_v5(&features, SbThreatType::UrlMalware);
    let list_info = ListInfo::new(&features, true, "UrlMalware", id, SbThreatType::UrlMalware);

    assert_eq!("UrlMalware_v5.store", list_info.filename());
    assert_eq!("UrlMalware.store", list_info.v4_filename());
    assert_eq!(Some(4), list_info.v5_prefix_size());
}

#[test]
fn test_list_info_non_sync_properties() {
    let mut features = FeatureList::default();
    features.set_enabled(&LOCAL_LISTS_USE_S_BV5, true);
    let id = ListIdentifier::new_v5(&features, SbThreatType::ApiAbuse);
    let list_info = ListInfo::new(&features, false, "", id, SbThreatType::ApiAbuse);

    assert_eq!("", list_info.filename());
    assert_eq!("", list_info.v4_filename());
    assert_eq!(None, list_info.v5_prefix_size());
}

/// `VerifyChecksumCalledAsync`: the callback runs later, not in the call, and
/// reports no store to reset when every checksum matches.
#[test]
fn verify_checksum_called_async() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let reply: Rc<RefCell<Option<Vec<ListIdentifier>>>> = Rc::new(RefCell::new(None));
        let out = reply.clone();
        db.borrow_mut().verify_checksum(Box::new(move |stores| {
            *out.borrow_mut() = Some(stores);
        }));
        // The callback is called asynchronously.
        assert!(reply.borrow().is_none());
        h.run_all();
        assert_eq!(reply.borrow_mut().take(), Some(Vec::new()));
    });
}

/// `VerifyChecksumCancelled`: when the database is destroyed before the checksum
/// reply runs, the callback is not called.
#[test]
fn verify_checksum_cancelled() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        db.borrow_mut()
            .verify_checksum(Box::new(move |_| flag.set(true)));
        assert!(!called.get());

        // The database is destroyed before the reply is run. Its checksum task
        // runs on the database sequence, and finds nothing to reply to.
        drop(db);
        h.run_all();
        assert!(!called.get());
    });
}
