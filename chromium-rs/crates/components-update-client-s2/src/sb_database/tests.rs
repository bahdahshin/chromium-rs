// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `components/safe_browsing/core/browser/db/sb_database_unittest.cc`.
//!
//! The C++ fakes derive from the real V4 and V5 stores, and override only
//! `GetMatchingHashPrefix` and `HasValidData`. [`FakeStore`] does the same with
//! the [`SbStore`] trait. The real stores are not in any slice, so an update is
//! applied by [`FakeStore::applied_copy`] instead of the real `ApplyUpdate`. It
//! writes the store file and an active hash file with the writer of
//! `components-safe-browsing-s6`, so that the cleanup of the database runs on
//! real files.
//!
//! Each parameterized run is on its own thread, so that the histograms it
//! records start empty.

use super::*;
use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TestClock;
use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    FetchThreatListUpdatesResponse_ListUpdateResponse_ResponseType, PlatformType, RawHashes,
    ThreatEntrySet, ThreatEntryType, ThreatType,
};
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    HashList, HashList_CompressedAdditionsOneof, RiceDeltaEncoded32Bit,
};
use components_safe_browsing_s2::features::LOCAL_LISTS_USE_S_BV5;
use components_safe_browsing_s4::sb_protocol_manager_util::{
    HashPrefixStr, ListInfo, ListUpdateResponse, SbThreatType,
};
use components_safe_browsing_s6::hash_prefix_container::{get_path, BufferedFileWriter};
use components_safe_browsing_s6::histograms::histograms;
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
    /// The state of the update that made the store. `GetStoreState()` in C++.
    state: String,
    /// The number of updates that made this store. It names the hash file.
    generation: u32,
    /// The active hash prefix file, if an update wrote one.
    hash_path: Option<PathBuf>,
    matches: MatchControl,
    default_matches: bool,
    metric_prefix: &'static str,
}

impl FakeStore {
    /// The store that an update of `response` makes, with its files written.
    /// `None` if the response is not valid, or if a file cannot be written.
    fn applied_copy(&self, response: &SbUpdateResponse) -> Option<FakeStore> {
        let (state, prefixes) = update_contents(response)?;
        let generation = self.generation + 1;
        let extension = format!("hash{generation}");
        // The store file has no contents in this fake, and the hash file has
        // the prefixes of the update.
        if !write_prefix_file(&self.base.store_path, "", &[]) {
            return None;
        }
        let hash_path = get_path(&self.base.store_path, &extension);
        if !write_prefix_file(&self.base.store_path, &extension, &prefixes) {
            return None;
        }
        Some(FakeStore {
            base: SbStoreBase::new(
                self.base.task_runner.clone(),
                &self.base.store_path,
                self.base.file_size,
            ),
            state,
            generation,
            hash_path: Some(hash_path),
            matches: self.matches.clone(),
            default_matches: self.default_matches,
            metric_prefix: self.metric_prefix,
        })
    }
}

/// Writes `prefixes` to the file of `store_path` with `extension`, with the
/// writer of the store. Returns whether the file was written.
fn write_prefix_file(store_path: &Path, extension: &str, prefixes: &[u8]) -> bool {
    let mut writer = BufferedFileWriter::new(store_path, 4, 4096, extension, "SafeBrowsing.Fake");
    writer.write(prefixes);
    writer.finish()
}

/// The state and the hash prefixes of an update, or `None` if the update is not
/// valid. A V4 update is valid when it is a full or a partial update. A V5
/// update is not valid when its additions claim entries that have no encoded
/// data, which the decoder rejects. The C++ fakes run the real update, which is
/// not in any slice.
///
/// The state is read as text. The states of the tests are ASCII.
fn update_contents(response: &SbUpdateResponse) -> Option<(String, Vec<u8>)> {
    if let Some(v4) = &response.v4_response {
        let valid_type = matches!(
            v4.response_type(),
            FetchThreatListUpdatesResponse_ListUpdateResponse_ResponseType::FULL_UPDATE
                | FetchThreatListUpdatesResponse_ListUpdateResponse_ResponseType::PARTIAL_UPDATE
        );
        if !valid_type {
            return None;
        }
        let mut prefixes = Vec::new();
        for addition in &v4.additions {
            prefixes.extend_from_slice(addition.raw_hashes().raw_hashes());
        }
        let state = String::from_utf8_lossy(v4.new_client_state()).into_owned();
        return Some((state, prefixes));
    }
    let v5 = response.v5_response.as_deref()?;
    let mut prefixes = Vec::new();
    if v5.has_additions_four_bytes() {
        let additions = v5.additions_four_bytes();
        if additions.entries_count > 0 && additions.encoded_data.is_empty() {
            return None;
        }
        prefixes.extend_from_slice(&additions.first_value.to_be_bytes());
    }
    let state = String::from_utf8_lossy(&v5.version).into_owned();
    Some((state, prefixes))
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
        let mut paths = vec![self.base.store_path.clone()];
        paths.extend(self.hash_path.iter().cloned());
        paths
    }

    fn reset(&mut self) {
        self.state.clear();
    }

    fn verify_checksum(&mut self) -> bool {
        true
    }

    /// Applies the update, and passes the new store on `runner`, as the real
    /// store does. Nothing is passed when the update is not valid, so the
    /// database keeps the old store.
    fn apply_update(
        &mut self,
        response: Box<SbUpdateResponse>,
        runner: Rc<dyn SequencedTaskRunner>,
        callback: UpdatedStoreReadyCallback,
    ) {
        let new_store = self.applied_copy(&response).map(|copy| {
            SbStorePtr::new(
                Box::new(copy),
                SbStoreDeleter::new(self.base.task_runner.clone()),
            )
        });
        runner.post_task(Box::new(move || callback(new_store)));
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

    fn get_store_state(&self) -> &[u8] {
        self.state.as_bytes()
    }

    fn get_metric_prefix(&self) -> String {
        self.metric_prefix.to_string()
    }
}

/// `FakeV4StoreFactory` and `FakeV5StoreFactory`: the same fake for both.
struct FakeStoreFactory {
    matches: MatchControl,
    default_matches: bool,
    use_v5: bool,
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
            state: String::new(),
            generation: 0,
            hash_path: None,
            matches: self.matches.clone(),
            default_matches: self.default_matches,
            metric_prefix: if self.use_v5 {
                "SafeBrowsing.V5Store"
            } else {
                "SafeBrowsing.V4Store"
            },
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

/// Sets a flag when it is dropped, to see when a callback is destroyed.
struct DropFlag(Rc<Cell<bool>>);

impl DropFlag {
    fn touch(&self) {}
}

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.set(true);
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
        // No factory of an earlier test is left in place.
        register_store_factory_for_test(None);
        let Some(temp_path) =
            components_zucchini_s2::utils::create_temp_directory("sb_database_test")
        else {
            panic!("no temporary directory for the database");
        };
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
            use_v5: self.use_v5,
        })));
    }

    /// The database environment. Without a registered factory, the stores come
    /// from these fakes, which take the place of the default V4 and V5 factories.
    fn env(&self) -> SbDatabaseEnv {
        SbDatabaseEnv {
            db_task_runner: Rc::new(self.db_queue.clone()),
            callback_task_runner: Rc::new(self.ui_queue.clone()),
            clock: Rc::new(self.clock.clone()),
            features: self.features.clone(),
            v4_store_factory: Rc::new(FakeStoreFactory {
                matches: self.matches.clone(),
                default_matches: false,
                use_v5: false,
            }),
            v5_store_factory: Rc::new(FakeStoreFactory {
                matches: self.matches.clone(),
                default_matches: false,
                use_v5: true,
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
/// tests do. Each run is on its own thread, so its histograms start empty.
fn for_each_store_version(body: fn(bool)) {
    for use_v5 in [false, true] {
        let result = std::thread::spawn(move || body(use_v5)).join();
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
    }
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

/// The state and the paths in use of each store, by identifier. A store that
/// an update replaced has other paths in use.
type Snapshot = HashMap<ListIdentifier, (String, Vec<PathBuf>)>;

fn snapshot(db: &Rc<RefCell<SbDatabase>>) -> Snapshot {
    db.borrow()
        .store_map
        .iter()
        .map(|(id, store)| {
            (
                *id,
                (
                    String::from_utf8_lossy(store.get_store_state()).into_owned(),
                    store.get_paths_in_use(),
                ),
            )
        })
        .collect()
}

/// `CreateFakeUpdateResponseMap` and `CreateUpdateResponseMapWithPrefix`: a
/// response for each identifier and state. `prefix` is the single 4-byte hash
/// prefix of each response. Without it, a valid response has no hashes and an
/// invalid one has a V5 addition that has no encoded data.
fn update_responses(
    use_v5: bool,
    states: &[(ListIdentifier, String)],
    prefix: Option<[u8; 4]>,
    valid: bool,
) -> SbUpdateResponseMap {
    let mut update_map = SbUpdateResponseMap::new();
    for (identifier, state) in states {
        let sb_response = if use_v5 {
            let additions = match (prefix, valid) {
                (Some(prefix), _) => Some(RiceDeltaEncoded32Bit {
                    first_value: u32::from_be_bytes(prefix),
                    rice_parameter: 3,
                    ..Default::default()
                }),
                (None, false) => Some(RiceDeltaEncoded32Bit {
                    rice_parameter: 3,
                    entries_count: 1,
                    ..Default::default()
                }),
                (None, true) => None,
            };
            let v5 = HashList {
                version: state.as_bytes().to_vec(),
                compressed_additions: additions
                    .map(HashList_CompressedAdditionsOneof::AdditionsFourBytes),
                ..Default::default()
            };
            SbUpdateResponse {
                v4_response: None,
                v5_response: Some(Box::new(v5)),
            }
        } else {
            let additions = prefix.map_or_else(Vec::new, |prefix| {
                vec![ThreatEntrySet {
                    raw_hashes: Some(RawHashes {
                        prefix_size: Some(4),
                        raw_hashes: Some(prefix.to_vec()),
                        unknown_fields: Vec::new(),
                    }),
                    ..Default::default()
                }]
            });
            let response_type = if valid {
                FetchThreatListUpdatesResponse_ListUpdateResponse_ResponseType::FULL_UPDATE
            } else {
                FetchThreatListUpdatesResponse_ListUpdateResponse_ResponseType::RESPONSE_TYPE_UNSPECIFIED
            };
            let lur = ListUpdateResponse {
                platform_type: Some(identifier.platform_type()),
                threat_entry_type: Some(identifier.threat_entry_type()),
                threat_type: Some(identifier.threat_type()),
                response_type: Some(response_type),
                additions,
                new_client_state: Some(state.as_bytes().to_vec()),
                ..Default::default()
            };
            SbUpdateResponse {
                v4_response: Some(Box::new(lur)),
                v5_response: None,
            }
        };
        update_map.insert(*identifier, Box::new(sb_response));
    }
    update_map
}

/// A callback for `ApplyUpdate`, and the flag that it sets when it runs.
fn flag_callback() -> (Rc<Cell<bool>>, DatabaseUpdatedCallback) {
    let flag = Rc::new(Cell::new(false));
    let inner = flag.clone();
    (flag, Rc::new(move || inner.set(true)))
}

/// `VerifyExpectedStoresState`: every store has the expected state, in the
/// database and in the state map. A store is new when `expect_new_stores` is
/// true, which shows as other paths in use. Otherwise it is the same store.
fn verify_expected_stores_state(
    db: &Rc<RefCell<SbDatabase>>,
    expected: &[(ListIdentifier, String)],
    before: &Snapshot,
    expect_new_stores: bool,
) {
    let state_map = db.borrow().get_store_state_map();
    let now = snapshot(db);
    assert_eq!(expected.len(), state_map.len());
    assert_eq!(expected.len(), now.len());
    for (identifier, state) in expected {
        assert_eq!(
            state_map.get(identifier).map(Vec::as_slice),
            Some(state.as_bytes())
        );
        let (current_state, current_paths) = &now[identifier];
        assert_eq!(current_state, state);
        let (_, before_paths) = &before[identifier];
        if expect_new_stores {
            assert_ne!(before_paths, current_paths);
        } else {
            assert_eq!(before_paths, current_paths);
        }
    }
}

/// `RunStartupInactiveStoreFilesCleanupTest`: creates the database over files
/// on disk, and checks which files and histograms the startup cleanup leaves.
fn run_startup_inactive_store_files_cleanup(
    use_v5: bool,
    delete_unused_stores: bool,
    create_unused_files: bool,
    expect_unused_files_deleted: bool,
    expect_time_recorded: bool,
    expected_cleanup_needed_sample: Option<bool>,
) {
    let h = Harness::new(use_v5, delete_unused_stores);
    h.register_factory(true);
    let (list_infos, identifiers, paths) = h.setup_list_infos();

    assert!(fs::create_dir_all(&h.database_dirname).is_ok());
    // Active store files should always exist.
    for path in &paths {
        assert!(fs::write(path, b"active_store").is_ok());
    }

    let deprecated_store = h.database_dirname.join("CertCsdDownloadAllowlist.store");
    let deprecated_store_hash = h.database_dirname.join("CertCsdDownloadAllowlist.store.0");
    let ip_malware_store = h.database_dirname.join("IpMalware.store");
    let stale_hash = paths[0].with_extension("store.old_ext");
    let non_store_file = h.database_dirname.join("unrelated_file.txt");
    if create_unused_files {
        assert!(fs::write(&deprecated_store, b"deprecated").is_ok());
        assert!(fs::write(&deprecated_store_hash, b"deprecated_hash").is_ok());
        assert!(fs::write(&ip_malware_store, b"ip_malware").is_ok());
        assert!(fs::write(&stale_hash, b"stale_hash").is_ok());
        assert!(fs::write(&non_store_file, b"unrelated").is_ok());
    }

    let _db = h.create_database(&list_infos, &identifiers, &paths);

    // Active store files should always exist.
    for path in &paths {
        assert!(path.exists());
    }

    if create_unused_files {
        // Unrelated non-store file should never be touched by cleanup.
        assert!(non_store_file.exists());
        for unused in [
            &deprecated_store,
            &deprecated_store_hash,
            &ip_malware_store,
            &stale_hash,
        ] {
            assert_eq!(unused.exists(), !expect_unused_files_deleted);
        }
    }

    let sink = histograms();
    assert_eq!(
        sink.total("SafeBrowsing.UnusedStoresCleanup.Time"),
        usize::from(expect_time_recorded)
    );
    match expected_cleanup_needed_sample {
        Some(needed) => assert_eq!(
            sink.samples("SafeBrowsing.UnusedStoresCleanup.Needed"),
            vec![i64::from(needed)]
        ),
        None => assert_eq!(sink.total("SafeBrowsing.UnusedStoresCleanup.Needed"), 0),
    }

    let cleaned = "SafeBrowsing.UnusedStoresCleanup.FileCount.Cleaned";
    let delete_failed = "SafeBrowsing.UnusedStoresCleanup.FileCount.DeleteFailed";
    let remaining = "SafeBrowsing.UnusedStoresCleanup.FileCount.ActiveRemaining";
    if expect_unused_files_deleted {
        assert_eq!(sink.samples(cleaned), vec![4]);
        assert_eq!(sink.samples(delete_failed), vec![0]);
        assert_eq!(sink.samples(remaining), vec![paths.len() as i64]);
    } else {
        assert_eq!(sink.total(cleaned), 0);
        assert_eq!(sink.total(delete_failed), 0);
        assert_eq!(sink.total(remaining), 0);
    }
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

/// `TestApplyUpdateWithNewStates`: an update with new states replaces the stores.
#[test]
fn test_apply_update_with_new_states() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let before = snapshot(&db);
        let expected: Vec<(ListIdentifier, String)> = identifiers
            .iter()
            .map(|id| (*id, format!("{}_fake", before[id].0)))
            .collect();

        let (flag, callback) = flag_callback();
        let responses = update_responses(use_v5, &expected, None, true);
        db.borrow_mut().apply_update(responses, callback);
        h.run_all();
        assert!(flag.get());

        verify_expected_stores_state(&db, &expected, &before, true);
    });
}

/// `CleanupExtraFilesAfterUpdate`: after a store update, the hash file of the
/// old store is deleted, and the new store file and hash file are kept.
#[test]
fn cleanup_extra_files_after_update() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        // Apply an initial update with hash prefixes to create initial hash files.
        let states_1: Vec<(ListIdentifier, String)> = identifiers
            .iter()
            .map(|id| (*id, "version_1".to_owned()))
            .collect();
        let (flag_1, callback_1) = flag_callback();
        let responses_1 = update_responses(use_v5, &states_1, Some(*b"abcd"), true);
        db.borrow_mut().apply_update(responses_1, callback_1);
        h.run_all();
        assert!(flag_1.get());

        // Verify that each store has a store file and an active hash file on disk.
        let mut stores_files = Vec::new();
        let first = snapshot(&db);
        for (identifier, store_path) in identifiers.iter().zip(&paths) {
            let (_, in_use) = &first[identifier];
            assert_eq!(in_use.len(), 2);
            assert_eq!(&in_use[0], store_path);
            assert!(store_path.exists());
            assert!(in_use[1].exists());
            stores_files.push((store_path.clone(), in_use[1].clone()));
        }

        // Apply a second update with different hash prefixes.
        let states_2: Vec<(ListIdentifier, String)> = identifiers
            .iter()
            .map(|id| (*id, "version_2".to_owned()))
            .collect();
        let (flag_2, callback_2) = flag_callback();
        let responses_2 = update_responses(use_v5, &states_2, Some(*b"wxyz"), true);
        db.borrow_mut().apply_update(responses_2, callback_2);
        h.run_all();
        assert!(flag_2.get());

        // Verify that for each store, the old hash file is deleted, and the new store
        // and hash file exist.
        let second = snapshot(&db);
        for (identifier, (store_path, old_hash_file)) in identifiers.iter().zip(&stores_files) {
            let (_, new_paths) = &second[identifier];
            assert_eq!(new_paths.len(), 2);
            assert_eq!(&new_paths[0], store_path);
            let new_hash_file = &new_paths[1];
            assert_ne!(old_hash_file, new_hash_file);
            assert!(!old_hash_file.exists());
            assert!(new_hash_file.exists());
            assert!(store_path.exists());
        }
    });
}

/// `TestApplyUpdateWithNoNewState`: an update with the states the stores have
/// changes no store.
#[test]
fn test_apply_update_with_no_new_state() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let before = snapshot(&db);
        let expected: Vec<(ListIdentifier, String)> = identifiers
            .iter()
            .map(|id| (*id, before[id].0.clone()))
            .collect();

        let (flag, callback) = flag_callback();
        let responses = update_responses(use_v5, &expected, None, true);
        db.borrow_mut().apply_update(responses, callback);
        h.run_all();
        assert!(flag.get());

        verify_expected_stores_state(&db, &expected, &before, false);
    });
}

/// `TestApplyUpdateWithEmptyUpdate`: an update with no responses changes no store.
#[test]
fn test_apply_update_with_empty_update() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let before = snapshot(&db);
        let expected: Vec<(ListIdentifier, String)> = identifiers
            .iter()
            .map(|id| (*id, before[id].0.clone()))
            .collect();

        let (flag, callback) = flag_callback();
        db.borrow_mut()
            .apply_update(update_responses(use_v5, &[], None, true), callback);
        h.run_all();
        assert!(flag.get());

        verify_expected_stores_state(&db, &expected, &before, false);
    });
}

/// `TestApplyUpdateWithInvalidUpdate`: an invalid update leaves the stores as
/// they are.
#[test]
fn test_apply_update_with_invalid_update() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let before = snapshot(&db);
        let expected: Vec<(ListIdentifier, String)> = identifiers
            .iter()
            .map(|id| (*id, before[id].0.clone()))
            .collect();

        let (flag, callback) = flag_callback();
        let responses = update_responses(use_v5, &expected, None, false);
        db.borrow_mut().apply_update(responses, callback);
        h.run_all();
        assert!(flag.get());

        verify_expected_stores_state(&db, &expected, &before, false);
    });
}

/// A store update that fails gives no new store, and the database keeps the old
/// store. The state and the paths of the stores do not change, and the update
/// still finishes.
#[test]
fn failed_store_update_keeps_old_store() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let before = snapshot(&db);
        // The states differ, so each store gets an update, and the update fails.
        let expected: Vec<(ListIdentifier, String)> = identifiers
            .iter()
            .map(|id| (*id, "version_1".to_owned()))
            .collect();

        let (flag, callback) = flag_callback();
        let responses = update_responses(use_v5, &expected, None, false);
        db.borrow_mut().apply_update(responses, callback);
        h.run_all();
        assert!(flag.get());

        let old_states: Vec<(ListIdentifier, String)> = identifiers
            .iter()
            .map(|id| (*id, before[id].0.clone()))
            .collect();
        verify_expected_stores_state(&db, &old_states, &before, false);
    });
}

/// `UsingWeakPtrDropsCallback`: the callback of an update is dropped with the
/// database, and is not called. In C++ the database is destroyed on its sequence
/// after the update is posted. Here it is destroyed at once, so the callback is
/// dropped then, and the posted update finds no database.
#[test]
fn using_weak_ptr_drops_callback() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        h.register_factory(true);
        let (list_infos, identifiers, paths) = h.setup_list_infos();
        let db = h.create_database(&list_infos, &identifiers, &paths);

        let dropped = Rc::new(Cell::new(false));
        let called = Rc::new(Cell::new(false));
        let guard = DropFlag(dropped.clone());
        let flag = called.clone();
        let callback: DatabaseUpdatedCallback = Rc::new(move || {
            guard.touch();
            flag.set(true);
        });

        let states = vec![(identifiers[1], "new_state".to_owned())];
        let responses = update_responses(use_v5, &states, None, true);
        db.borrow_mut().apply_update(responses, callback);

        // Destroy the database before its update runs.
        drop(db);
        h.run_all();
        assert!(dropped.get());
        assert!(!called.get());
    });
}

/// `TestRecordFileSizeHistograms`: the database records the size of its stores,
/// with the names of the V4 or V5 store.
#[test]
fn test_record_file_size_histograms() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        let features = h.features.clone();
        let (malware, soceng, malware_name, soceng_name) = if use_v5 {
            (
                ListIdentifier::new_v5(&features, SbThreatType::UrlMalware),
                ListIdentifier::new_v5(&features, SbThreatType::UrlPhishing),
                "UrlMalware_v5.store",
                "UrlSoceng_v5.store",
            )
        } else {
            (
                ListIdentifier::new_v4(
                    &features,
                    PlatformType::WINDOWS_PLATFORM,
                    ThreatEntryType::URL,
                    ThreatType::MALWARE_THREAT,
                ),
                ListIdentifier::new_v4(
                    &features,
                    PlatformType::WINDOWS_PLATFORM,
                    ThreatEntryType::URL,
                    ThreatType::SOCIAL_ENGINEERING,
                ),
                "UrlMalware.store",
                "UrlSoceng.store",
            )
        };
        let list_infos: ListInfos = vec![
            ListInfo::new(
                &features,
                true,
                "UrlMalware",
                malware,
                SbThreatType::UrlMalware,
            ),
            ListInfo::new(
                &features,
                true,
                "UrlSoceng",
                soceng,
                SbThreatType::UrlPhishing,
            ),
        ];
        let paths = vec![
            h.database_dirname.join(malware_name),
            h.database_dirname.join(soceng_name),
        ];
        let db = h.create_database(&list_infos, &[malware, soceng], &paths);

        // Record and verify histograms.
        db.borrow().record_file_size_histograms();
        let (prefix, malware_suffix, soceng_suffix) = if use_v5 {
            ("SafeBrowsing.V5Database", "UrlMalware_v5", "UrlSoceng_v5")
        } else {
            ("SafeBrowsing.V4Database", "UrlMalware", "UrlSoceng")
        };
        let sink = histograms();
        for name in [
            format!("{prefix}.Size"),
            format!("{prefix}.SizeLinear"),
            format!("{prefix}.Size.{malware_suffix}"),
            format!("{prefix}.Size.{soceng_suffix}"),
        ] {
            assert_eq!(sink.samples(&name), vec![0], "{name}");
        }
    });
}

/// `TestRecordDatabaseUpdateLatency`: the update latency is recorded after each
/// update that has a previous one. It is recorded from the store update when a
/// store changes, and from the update itself when none does.
#[test]
fn test_record_database_update_latency() {
    for_each_store_version(|use_v5| {
        let h = Harness::new(use_v5, true);
        let malware = if use_v5 {
            ListIdentifier::new_v5(&h.features, SbThreatType::UrlMalware)
        } else {
            ListIdentifier::new_v4(
                &h.features,
                PlatformType::WINDOWS_PLATFORM,
                ThreatEntryType::URL,
                ThreatType::MALWARE_THREAT,
            )
        };
        let list_infos: ListInfos = vec![ListInfo::new(
            &h.features,
            true,
            "UrlMalware",
            malware,
            SbThreatType::UrlMalware,
        )];
        let file_name = if use_v5 {
            "UrlMalware_v5.store"
        } else {
            "UrlMalware.store"
        };
        let paths = vec![h.database_dirname.join(file_name)];
        let db = h.create_database(&list_infos, &[malware], &paths);

        let latency_metric = if use_v5 {
            "SafeBrowsing.V5Database.UpdateLatency"
        } else {
            "SafeBrowsing.V4Database.UpdateLatency"
        };
        let sink = histograms();

        // First update to set last_update_ and version to "version_1".
        let states = |state: &str| vec![(malware, state.to_owned())];
        let (flag, callback) = flag_callback();
        let responses = update_responses(use_v5, &states("version_1"), None, true);
        db.borrow_mut().apply_update(responses, callback);
        h.run_all();
        assert!(flag.get());

        // Histogram should not be logged yet.
        assert_eq!(sink.total(latency_metric), 0);

        // Second update to "version_2" should log the histogram. Logged from
        // `UpdatedStoreReady`.
        let (flag, callback) = flag_callback();
        let responses = update_responses(use_v5, &states("version_2"), None, true);
        db.borrow_mut().apply_update(responses, callback);
        h.run_all();
        assert!(flag.get());

        // Histogram should be logged now.
        assert_eq!(sink.total(latency_metric), 1);

        // Third update to "version_2" (no change) should log the histogram again.
        // Logged from `ApplyUpdate`.
        let (flag, callback) = flag_callback();
        let responses = update_responses(use_v5, &states("version_2"), None, true);
        db.borrow_mut().apply_update(responses, callback);
        h.run_all();
        assert!(flag.get());

        // Histogram should be logged again (total 2).
        assert_eq!(sink.total(latency_metric), 2);
    });
}

/// `DeleteUnusedStoreFilesOnStartup`: the unused store files are deleted when the
/// database starts, and the cleanup is recorded.
#[test]
fn delete_unused_store_files_on_startup() {
    for_each_store_version(|use_v5| {
        run_startup_inactive_store_files_cleanup(use_v5, true, true, true, true, Some(true));
    });
}

/// `DeleteUnusedStoreFilesOnStartup_NoUnusedFiles`: without unused files nothing
/// is deleted, and the cleanup is recorded as not needed.
#[test]
fn delete_unused_store_files_on_startup_no_unused_files() {
    for_each_store_version(|use_v5| {
        run_startup_inactive_store_files_cleanup(use_v5, true, false, false, true, Some(false));
    });
}

/// `UnusedStoreFilesNotDeletedWhenFeatureDisabled`: with the feature off, the
/// unused files stay, and no cleanup is recorded.
#[test]
fn unused_store_files_not_deleted_when_feature_disabled() {
    for_each_store_version(|use_v5| {
        run_startup_inactive_store_files_cleanup(use_v5, false, true, false, false, None);
    });
}
