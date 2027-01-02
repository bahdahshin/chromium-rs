// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/session_proto_db/session_proto_db_unittest.cc`.
//!
//! The C++ test uses `leveldb_proto::test::FakeDB`. Its operations apply their
//! writes at once and keep their callbacks until the test runs them, and
//! [`FakeDb`] does the same. The messages of the two test protos are written
//! out here, since no crate has them. The UI thread of the C++ test is a
//! [`TaskQueue`], and `RunUntilIdle` runs it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use components_autofill_s13::session_proto_storage::{
    KeyAndValue, LoadCallback, OperationCallback, SessionProtoStorage,
};
use components_history_s1::proto_database::{
    DestroyCallback, InitStatus, InitStatusCallback, InternalGetCallback, InternalLoadCallback,
    InternalLoadKeysAndEntriesCallback, KeyEntryVector, KeyFilter, KeyIteratorController,
    LoadKeysCallback, ProtoDatabase, SimpleOptions, UpdateCallback,
};

use super::{ProtoKey, SessionProtoDB, ORPHANED_DATA_COUNT_HISTOGRAM_NAME};

/// `persisted_state_db::PersistedStateContentProto`.
#[derive(Clone, Debug, Default, PartialEq)]
struct PersistedStateContentProto {
    key: Vec<u8>,
    content_data: Vec<u8>,
}

impl ProtoKey for PersistedStateContentProto {
    fn key(&self) -> &[u8] {
        &self.key
    }
}

/// `session_proto_db::SessionProtoDBTestProto`.
#[derive(Clone, Debug, Default, PartialEq)]
struct SessionProtoDbTestProto {
    key: Vec<u8>,
    b: i32,
}

impl ProtoKey for SessionProtoDbTestProto {
    fn key(&self) -> &[u8] {
        &self.key
    }
}

/// `BuildProto(key, byte_array)`.
fn build_proto(key: &str, byte_array: &[u8]) -> PersistedStateContentProto {
    PersistedStateContentProto {
        key: key.as_bytes().to_vec(),
        content_data: byte_array.to_vec(),
    }
}

/// `BuildTestProto(key, value)`.
fn build_test_proto(key: &str, value: i32) -> SessionProtoDbTestProto {
    SessionProtoDbTestProto {
        key: key.as_bytes().to_vec(),
        b: value,
    }
}

const MOCK_KEY_A: &str = "A_key";
const MOCK_KEY_PREFIX_A: &str = "A";
const MOCK_KEY_B: &str = "B_key";
const MATCHING_DATA_ID_FOR_MAINTENANCE: &str = "SPTD";
const NON_MATCHING_DATA_ID_FOR_MAINTENANCE: &str = "asdf";
const SPTD_TAB1_KEY: &str = "1_SPTD";
const SPTD_TAB2_KEY: &str = "2_SPTD";
const SPTD_TAB3_KEY: &str = "3_SPTD";
const MPTD_TAB1_KEY: &str = "1_MPTD";

fn mock_value_a() -> PersistedStateContentProto {
    build_proto(MOCK_KEY_A, &[0xfa, 0x5b, 0x4c, 0x12])
}

fn mock_value_b() -> PersistedStateContentProto {
    build_proto(MOCK_KEY_B, &[0x3c, 0x9f, 0x5e, 0x69])
}

fn sptd_tab1_value() -> PersistedStateContentProto {
    build_proto(SPTD_TAB1_KEY, &[0x5b, 0x2c])
}

fn sptd_tab2_value() -> PersistedStateContentProto {
    build_proto(SPTD_TAB2_KEY, &[0xfe, 0xab])
}

fn sptd_tab3_value() -> PersistedStateContentProto {
    build_proto(SPTD_TAB3_KEY, &[0x0a, 0x1b])
}

fn mptd_tab1_value() -> PersistedStateContentProto {
    build_proto(MPTD_TAB1_KEY, &[0xaa, 0x3b])
}

/// The entries of a fake database, by key.
type Storage<T> = Rc<RefCell<BTreeMap<Vec<u8>, T>>>;

/// The callbacks that the fake database holds until the test runs them.
#[derive(Default)]
struct FakeState {
    /// The callback of `Init`.
    init_callback: Option<InitStatusCallback>,
    /// The callback of `GetEntry`.
    get_callback: Option<Box<dyn FnOnce(bool)>>,
    /// The callback of the last load.
    load_callback: Option<Box<dyn FnOnce(bool)>>,
    /// The callback of the last update.
    update_callback: Option<UpdateCallback>,
    /// The callback of `Destroy`.
    destroy_callback: Option<DestroyCallback>,
}

/// `leveldb_proto::test::FakeDB<T>`.
struct FakeDb<T> {
    storage: Storage<T>,
    state: Rc<RefCell<FakeState>>,
}

/// The test's handle to the [`FakeDb`] it made.
#[derive(Clone)]
struct FakeDbHandle {
    state: Rc<RefCell<FakeState>>,
}

/// Makes a fake database over `storage`, and the handle of the test to it.
fn make_fake_db<T>(storage: Storage<T>) -> (Box<FakeDb<T>>, FakeDbHandle) {
    let state = Rc::new(RefCell::new(FakeState::default()));
    (
        Box::new(FakeDb {
            storage,
            state: state.clone(),
        }),
        FakeDbHandle { state },
    )
}

/// Runs the callback that the test asks for. Fails if none is pending.
fn run_pending(callback: Option<Box<dyn FnOnce(bool)>>, success: bool, name: &str) {
    match callback {
        Some(callback) => callback(success),
        None => panic!("{name} is called without a pending operation"),
    }
}

impl FakeDbHandle {
    /// `FakeDB::InitStatusCallback(status)`.
    fn init_status_callback(&self, status: InitStatus) {
        let callback = self.state.borrow_mut().init_callback.take();
        match callback {
            Some(callback) => callback(status),
            None => panic!("InitStatusCallback is called without an Init"),
        }
    }

    /// `FakeDB::GetCallback(success)`.
    fn get_callback(&self, success: bool) {
        let callback = self.state.borrow_mut().get_callback.take();
        run_pending(callback, success, "GetCallback");
    }

    /// `FakeDB::LoadCallback(success)`.
    fn load_callback(&self, success: bool) {
        let callback = self.state.borrow_mut().load_callback.take();
        run_pending(callback, success, "LoadCallback");
    }

    /// `FakeDB::UpdateCallback(success)`.
    fn update_callback(&self, success: bool) {
        let callback = self.state.borrow_mut().update_callback.take();
        run_pending(callback, success, "UpdateCallback");
    }
}

impl<T: Clone + 'static> ProtoDatabase<T, T> for FakeDb<T> {
    type ReadOptions = ();
    type DbOptions = SimpleOptions;

    fn init(&mut self, callback: InitStatusCallback) {
        self.state.borrow_mut().init_callback = Some(callback);
    }

    fn init_with_options(
        &mut self,
        _unique_db_options: &SimpleOptions,
        callback: InitStatusCallback,
    ) {
        self.init(callback);
    }

    /// `FakeDB::UpdateEntries`: the writes apply now, the callback waits.
    fn update_entries(
        &mut self,
        entries_to_save: KeyEntryVector<T>,
        keys_to_remove: Vec<Vec<u8>>,
        callback: UpdateCallback,
    ) {
        {
            let mut storage = self.storage.borrow_mut();
            for (key, value) in entries_to_save {
                storage.insert(key, value);
            }
            for key in &keys_to_remove {
                storage.remove(key);
            }
        }
        self.state.borrow_mut().update_callback = Some(callback);
    }

    /// `FakeDB::UpdateEntriesWithRemoveFilter`.
    fn update_entries_with_remove_filter(
        &mut self,
        entries_to_save: KeyEntryVector<T>,
        delete_key_filter: &KeyFilter,
        callback: UpdateCallback,
    ) {
        {
            let mut storage = self.storage.borrow_mut();
            storage.retain(|key, _| !delete_key_filter(key));
            for (key, value) in entries_to_save {
                storage.insert(key, value);
            }
        }
        self.state.borrow_mut().update_callback = Some(callback);
    }

    /// `FakeDB::LoadEntries`: the entries are read now, and the callback waits.
    fn load_entries(&mut self, callback: InternalLoadCallback<T>) {
        let values: Vec<T> = self.storage.borrow().values().cloned().collect();
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(values))));
    }

    /// `FakeDB::LoadEntriesWithFilter`.
    fn load_entries_with_filter(&mut self, filter: &KeyFilter, callback: InternalLoadCallback<T>) {
        let values: Vec<T> = self
            .storage
            .borrow()
            .iter()
            .filter(|(key, _)| filter(key))
            .map(|(_, value)| value.clone())
            .collect();
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(values))));
    }

    /// `FakeDB::LoadEntriesWithFilter` with read options and a key prefix.
    fn load_entries_with_filter_and_options(
        &mut self,
        key_filter: &KeyFilter,
        _options: &(),
        target_prefix: &[u8],
        callback: InternalLoadCallback<T>,
    ) {
        let values: Vec<T> = self
            .storage
            .borrow()
            .iter()
            .filter(|(key, _)| key_filter(key) && key.starts_with(target_prefix))
            .map(|(_, value)| value.clone())
            .collect();
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(values))));
    }

    fn load_keys_and_entries(&mut self, _callback: InternalLoadKeysAndEntriesCallback<T>) {
        panic!("FakeDb::load_keys_and_entries is not used by the session proto db tests");
    }

    fn load_keys_and_entries_with_filter(
        &mut self,
        _filter: &KeyFilter,
        _callback: InternalLoadKeysAndEntriesCallback<T>,
    ) {
        panic!(
            "FakeDb::load_keys_and_entries_with_filter is not used by the session proto db tests"
        );
    }

    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        _filter: &KeyFilter,
        _options: &(),
        _target_prefix: &[u8],
        _callback: InternalLoadKeysAndEntriesCallback<T>,
    ) {
        panic!(
            "FakeDb::load_keys_and_entries_with_filter_and_options is not used by the session proto db tests"
        );
    }

    fn load_keys_and_entries_in_range(
        &mut self,
        _start: &[u8],
        _end: &[u8],
        _callback: InternalLoadKeysAndEntriesCallback<T>,
    ) {
        panic!("FakeDb::load_keys_and_entries_in_range is not used by the session proto db tests");
    }

    fn load_keys_and_entries_while(
        &mut self,
        _start: &[u8],
        _controller: &KeyIteratorController,
        _callback: InternalLoadKeysAndEntriesCallback<T>,
    ) {
        panic!("FakeDb::load_keys_and_entries_while is not used by the session proto db tests");
    }

    fn load_keys(&mut self, _callback: LoadKeysCallback) {
        panic!("FakeDb::load_keys is not used by the session proto db tests");
    }

    /// `FakeDB::GetEntry`: the entry is read now, and the callback waits.
    fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<T>) {
        let entry: Option<T> = self.storage.borrow().get(key).cloned();
        self.state.borrow_mut().get_callback =
            Some(Box::new(move |success| callback(success, entry)));
    }

    /// `FakeDB::Destroy`: the entries are removed now, and the callback waits.
    fn destroy(&mut self, callback: DestroyCallback) {
        self.storage.borrow_mut().clear();
        self.state.borrow_mut().destroy_callback = Some(callback);
    }
}

/// Collects the results of operations.
type OpResults = Rc<RefCell<Vec<bool>>>;

/// Collects the results of loads.
type LoadResults<T> = Rc<RefCell<Vec<(bool, Vec<KeyAndValue<T>>)>>>;

/// An operation callback that records its result.
fn op_recorder(results: &OpResults) -> OperationCallback {
    let results = results.clone();
    Box::new(move |success| results.borrow_mut().push(success))
}

/// A load callback that records its result.
fn load_recorder<T: 'static>(results: &LoadResults<T>) -> LoadCallback<T> {
    let results = results.clone();
    Box::new(move |success, found| results.borrow_mut().push((success, found)))
}

/// Takes what a recorder has collected so far.
fn take<T>(recorded: &Rc<RefCell<Vec<T>>>) -> Vec<T> {
    std::mem::take(&mut *recorded.borrow_mut())
}

/// `GetEvaluationPersistedStateDB`: the loaded entries at the positions of
/// `expected` have the expected keys and content. Other entries are not
/// compared, as in the C++ test.
fn check_loaded(
    results: &LoadResults<PersistedStateContentProto>,
    expected: &[(&str, &PersistedStateContentProto)],
) {
    let loads = take(results);
    assert_eq!(loads.len(), 1, "the load callback runs once");
    let (_, found) = &loads[0];
    for (i, (key, value)) in expected.iter().enumerate() {
        let (found_key, found_value) = found
            .get(i)
            .unwrap_or_else(|| panic!("no entry {i} was loaded"));
        assert_eq!(found_key.as_slice(), key.as_bytes());
        assert_eq!(found_value.content_data, value.content_data);
    }
}

/// `GetEmptyEvaluationPersistedStateDB`: the load succeeded and found nothing.
fn check_loaded_empty(results: &LoadResults<PersistedStateContentProto>) {
    let loads = take(results);
    assert_eq!(loads.len(), 1, "the load callback runs once");
    assert!(loads[0].0, "the load succeeds");
    assert!(loads[0].1.is_empty(), "no entry is found");
}

/// The fixture of `SessionProtoDBTest` for the persisted state database.
struct Harness {
    /// `persisted_state_db_`.
    db: SessionProtoDB<PersistedStateContentProto>,
    /// `content_db_`.
    content_db: FakeDbHandle,
    /// The UI thread of the test.
    ui: TaskQueue,
    /// The UMA histograms of the database.
    histograms: Histograms,
}

impl Harness {
    /// `InitPersistedStateDBWithoutCallback`: the database starts, and its
    /// initialization waits for the test.
    fn without_init() -> Self {
        let content_storage: Storage<PersistedStateContentProto> = Rc::default();
        let (storage_db, content_db) = make_fake_db(content_storage);
        let ui = TaskQueue::default();
        let histograms = Histograms::default();
        let db = SessionProtoDB::from_storage_database(storage_db, ui.clone(), histograms.clone());
        Self {
            db,
            content_db,
            ui,
            histograms,
        }
    }

    /// `InitPersistedStateDB`: the database initializes with `kOK`.
    fn init() -> Self {
        let harness = Self::without_init();
        harness.content_db.init_status_callback(InitStatus::Ok);
        harness.run_until_idle();
        harness
    }

    /// `RunUntilIdle`.
    fn run_until_idle(&self) {
        self.ui.run_until_idle();
    }

    /// `InsertContent`: inserts `value` for `key`, and the write succeeds.
    fn insert_content(&mut self, key: &str, value: &PersistedStateContentProto) {
        let results: OpResults = Rc::default();
        self.db
            .insert_content(key.as_bytes(), value, op_recorder(&results));
        self.content_db.update_callback(true);
        self.run_until_idle();
        assert_eq!(take(&results), vec![true]);
    }

    /// `LoadContentWithPrefix` of `key`, whose load succeeds. The result is
    /// checked against `expected`.
    fn load_content_with_prefix(
        &mut self,
        key: &str,
        expected: &[(&str, &PersistedStateContentProto)],
    ) {
        let results: LoadResults<PersistedStateContentProto> = Rc::default();
        self.db
            .load_content_with_prefix(key.as_bytes(), load_recorder(&results));
        self.content_db.load_callback(true);
        self.run_until_idle();
        check_loaded(&results, expected);
    }

    /// `InsertContentAndVerify`.
    fn insert_content_and_verify(&mut self, key: &str, value: &PersistedStateContentProto) {
        self.insert_content(key, value);
        self.verify_content(key, value);
    }

    /// `VerifyContent`.
    fn verify_content(&mut self, key: &str, value: &PersistedStateContentProto) {
        self.load_content_with_prefix(key, &[(key, value)]);
    }

    /// `VerifyContentEmpty`.
    fn verify_content_empty(&mut self, key: &str) {
        let results: LoadResults<PersistedStateContentProto> = Rc::default();
        self.db
            .load_content_with_prefix(key.as_bytes(), load_recorder(&results));
        self.content_db.load_callback(true);
        self.run_until_idle();
        check_loaded_empty(&results);
    }

    /// `PerformMaintenance`: the load and the removal both succeed.
    fn perform_maintenance(&mut self, keys_to_keep: &[&str], data_id: &str) {
        let results: OpResults = Rc::default();
        let keys: Vec<Vec<u8>> = keys_to_keep
            .iter()
            .map(|key| key.as_bytes().to_vec())
            .collect();
        self.db
            .perform_maintenance(&keys, data_id.as_bytes(), op_recorder(&results));
        self.content_db.load_callback(true);
        self.content_db.update_callback(true);
        self.run_until_idle();
        assert_eq!(take(&results), vec![true]);
    }

    /// The number of deferred operations, `deferred_operations().size()`.
    fn deferred_operations(&self) -> usize {
        self.db.inner.state.borrow().deferred_operations.len()
    }

    /// `FailedToInit()`.
    fn failed_to_init(&self) -> bool {
        matches!(
            self.db.inner.state.borrow().database_status,
            Some(status) if status != InitStatus::Ok
        )
    }

    /// `InitStatusUnknown()`.
    fn init_status_unknown(&self) -> bool {
        self.db.inner.state.borrow().database_status.is_none()
    }
}

/// `TestArbitraryProto`: a second database of another proto type works at the
/// same time as the first one.
#[test]
fn test_arbitrary_proto() {
    let storage: Storage<SessionProtoDbTestProto> = Rc::default();
    let (fake, handle) = make_fake_db(storage.clone());
    let ui = TaskQueue::default();
    let db = SessionProtoDB::from_storage_database(fake, ui.clone(), Histograms::default());
    handle.init_status_callback(InitStatus::Ok);
    ui.run_until_idle();

    let test_proto = build_test_proto(MOCK_KEY_A, 42);
    let results: OpResults = Rc::default();
    db.insert_content(MOCK_KEY_A.as_bytes(), &test_proto, op_recorder(&results));
    handle.update_callback(true);
    ui.run_until_idle();
    assert_eq!(take(&results), vec![true]);

    let loads: LoadResults<SessionProtoDbTestProto> = Rc::default();
    let recorder = loads.clone();
    db.load_content_with_prefix(
        MOCK_KEY_A.as_bytes(),
        Box::new(move |success, found| recorder.borrow_mut().push((success, found))),
    );
    handle.load_callback(true);
    ui.run_until_idle();
    let loaded = take(&loads);
    assert_eq!(loaded.len(), 1);
    let (_, found) = &loaded[0];
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0.as_slice(), MOCK_KEY_A.as_bytes());
    assert_eq!(found[0].1.b, 42);
}

/// `TestInit`.
#[test]
fn test_init() {
    let h = Harness::init();
    assert!(!h.failed_to_init());
}

/// `TestKeyInsertionSucceeded`.
#[test]
fn test_key_insertion_succeeded() {
    let mut h = Harness::init();
    let results: OpResults = Rc::default();
    h.db.insert_content(
        MOCK_KEY_A.as_bytes(),
        &mock_value_a(),
        op_recorder(&results),
    );
    h.content_db.update_callback(true);
    h.run_until_idle();
    assert_eq!(take(&results), vec![true]);

    h.load_content_with_prefix(MOCK_KEY_A, &[(MOCK_KEY_A, &mock_value_a())]);
}

/// `TestKeyInsertionFailed`.
#[test]
fn test_key_insertion_failed() {
    let mut h = Harness::init();
    let results: OpResults = Rc::default();
    h.db.insert_content(
        MOCK_KEY_A.as_bytes(),
        &mock_value_a(),
        op_recorder(&results),
    );
    h.content_db.update_callback(false);
    h.run_until_idle();
    assert_eq!(take(&results), vec![false]);

    // The C++ test expects nothing to be compared here.
    h.load_content_with_prefix(MOCK_KEY_A, &[]);
}

/// `TestKeyInsertionPrefix`.
#[test]
fn test_key_insertion_prefix() {
    let mut h = Harness::init();
    h.insert_content(MOCK_KEY_A, &mock_value_a());
    h.load_content_with_prefix(MOCK_KEY_PREFIX_A, &[(MOCK_KEY_A, &mock_value_a())]);
}

/// `TestLoadOneEntry`.
#[test]
fn test_load_one_entry() {
    let mut h = Harness::init();
    h.insert_content(MOCK_KEY_A, &mock_value_a());
    h.insert_content(MOCK_KEY_B, &mock_value_b());

    let results: LoadResults<PersistedStateContentProto> = Rc::default();
    h.db.load_one_entry(MOCK_KEY_A.as_bytes(), load_recorder(&results));
    h.content_db.get_callback(true);
    h.run_until_idle();
    check_loaded(&results, &[(MOCK_KEY_A, &mock_value_a())]);

    h.db.load_one_entry(MOCK_KEY_B.as_bytes(), load_recorder(&results));
    h.content_db.get_callback(true);
    h.run_until_idle();
    check_loaded(&results, &[(MOCK_KEY_B, &mock_value_b())]);
}

/// `TestLoadAllEntries`.
#[test]
fn test_load_all_entries() {
    let mut h = Harness::init();
    h.insert_content(MOCK_KEY_A, &mock_value_a());
    h.insert_content(MOCK_KEY_B, &mock_value_b());

    let results: LoadResults<PersistedStateContentProto> = Rc::default();
    h.db.load_all_entries(load_recorder(&results));
    h.content_db.load_callback(true);
    h.run_until_idle();
    check_loaded(
        &results,
        &[(MOCK_KEY_A, &mock_value_a()), (MOCK_KEY_B, &mock_value_b())],
    );
}

/// `TestDeleteWithPrefix`.
#[test]
fn test_delete_with_prefix() {
    let mut h = Harness::init();
    h.insert_content(MOCK_KEY_A, &mock_value_a());
    h.load_content_with_prefix(MOCK_KEY_A, &[(MOCK_KEY_A, &mock_value_a())]);

    let results: OpResults = Rc::default();
    h.db.delete_content_with_prefix(MOCK_KEY_PREFIX_A.as_bytes(), op_recorder(&results));
    h.content_db.update_callback(true);
    h.run_until_idle();
    assert_eq!(take(&results), vec![true]);

    h.verify_content_empty(MOCK_KEY_A);
}

/// `TestDeleteOneEntry`.
#[test]
fn test_delete_one_entry() {
    let mut h = Harness::init();
    h.insert_content(MOCK_KEY_A, &mock_value_a());
    h.load_content_with_prefix(MOCK_KEY_A, &[(MOCK_KEY_A, &mock_value_a())]);

    // Deleting the key "A" removes nothing, since the key is "A_key".
    let results: OpResults = Rc::default();
    h.db.delete_one_entry(MOCK_KEY_PREFIX_A.as_bytes(), op_recorder(&results));
    h.content_db.update_callback(false);
    h.run_until_idle();
    assert_eq!(take(&results), vec![false]);
    h.load_content_with_prefix(MOCK_KEY_A, &[(MOCK_KEY_A, &mock_value_a())]);

    h.db.delete_one_entry(MOCK_KEY_A.as_bytes(), op_recorder(&results));
    h.content_db.update_callback(true);
    h.run_until_idle();
    assert_eq!(take(&results), vec![true]);
    h.verify_content_empty(MOCK_KEY_PREFIX_A);
}

/// `TestDeferredOperations`.
#[test]
fn test_deferred_operations() {
    let h = Harness::without_init();
    h.run_until_idle();
    assert!(h.init_status_unknown());

    let ops: OpResults = Rc::default();
    let loads: LoadResults<PersistedStateContentProto> = Rc::default();
    h.db.insert_content(MOCK_KEY_A.as_bytes(), &mock_value_a(), op_recorder(&ops));
    h.db.load_content_with_prefix(MOCK_KEY_A.as_bytes(), load_recorder(&loads));
    assert_eq!(h.deferred_operations(), 2);

    h.content_db.init_status_callback(InitStatus::Ok);
    assert!(!h.failed_to_init());
    h.content_db.update_callback(true);
    h.content_db.load_callback(true);
    h.run_until_idle();
    assert_eq!(take(&ops), vec![true]);
    check_loaded(&loads, &[(MOCK_KEY_A, &mock_value_a())]);
    assert_eq!(h.deferred_operations(), 0);

    let ops: OpResults = Rc::default();
    let loads: LoadResults<PersistedStateContentProto> = Rc::default();
    h.db.delete_content_with_prefix(MOCK_KEY_A.as_bytes(), op_recorder(&ops));
    assert_eq!(h.deferred_operations(), 0);
    h.content_db.update_callback(true);
    h.db.load_content_with_prefix(MOCK_KEY_A.as_bytes(), load_recorder(&loads));
    assert_eq!(h.deferred_operations(), 0);
    h.content_db.load_callback(true);
    h.run_until_idle();
    assert_eq!(take(&ops), vec![true]);
    check_loaded_empty(&loads);
}

/// `TestInitializationFailure`.
#[test]
fn test_initialization_failure() {
    let h = Harness::without_init();
    h.run_until_idle();
    assert!(h.init_status_unknown());

    // Do some operations before database status is known.
    let ops: OpResults = Rc::default();
    let loads: LoadResults<PersistedStateContentProto> = Rc::default();
    h.db.insert_content(MOCK_KEY_A.as_bytes(), &mock_value_a(), op_recorder(&ops));
    h.db.load_content_with_prefix(MOCK_KEY_A.as_bytes(), load_recorder(&loads));
    h.db.delete_content_with_prefix(MOCK_KEY_A.as_bytes(), op_recorder(&ops));
    assert_eq!(h.deferred_operations(), 3);

    // Error initializing database.
    h.content_db.init_status_callback(InitStatus::Error);
    assert!(h.failed_to_init());
    h.run_until_idle();
    // The deferred operations failed in order, and the load returned nothing.
    assert_eq!(take(&ops), vec![false, false]);
    assert_eq!(take(&loads).len(), 1);
    assert_eq!(h.deferred_operations(), 0);

    // More operations just fail, as the database failed to initialize.
    let ops: OpResults = Rc::default();
    let loads: LoadResults<PersistedStateContentProto> = Rc::default();
    h.db.insert_content(MOCK_KEY_A.as_bytes(), &mock_value_a(), op_recorder(&ops));
    h.db.load_content_with_prefix(MOCK_KEY_A.as_bytes(), load_recorder(&loads));
    h.db.delete_content_with_prefix(MOCK_KEY_A.as_bytes(), op_recorder(&ops));
    // The operations return at once, as the database failed to initialize.
    assert_eq!(h.deferred_operations(), 0);
    h.run_until_idle();
    assert_eq!(take(&ops), vec![false, false]);
    // The failed database replies with a failure and no entries.
    let loaded = take(&loads);
    assert_eq!(loaded.len(), 1);
    assert!(!loaded[0].0);
    assert!(loaded[0].1.is_empty());
}

/// `TestUpdateEntries`.
#[test]
fn test_update_entries() {
    let mut h = Harness::init();
    h.insert_content(MOCK_KEY_A, &mock_value_a());

    // Do one update and one insert for the UpdateEntries call.
    let results: OpResults = Rc::default();
    h.db.update_entries(
        Some(vec![
            (MOCK_KEY_A.as_bytes().to_vec(), mock_value_b()),
            (MOCK_KEY_B.as_bytes().to_vec(), mock_value_a()),
        ]),
        Some(Vec::new()),
        op_recorder(&results),
    );
    h.content_db.update_callback(true);
    h.run_until_idle();
    assert_eq!(take(&results), vec![true]);

    let loads: LoadResults<PersistedStateContentProto> = Rc::default();
    h.db.load_one_entry(MOCK_KEY_A.as_bytes(), load_recorder(&loads));
    h.content_db.get_callback(true);
    h.run_until_idle();
    check_loaded(&loads, &[(MOCK_KEY_B, &mock_value_b())]);

    h.db.load_one_entry(MOCK_KEY_B.as_bytes(), load_recorder(&loads));
    h.content_db.get_callback(true);
    h.run_until_idle();
    check_loaded(&loads, &[(MOCK_KEY_A, &mock_value_a())]);

    // Reverts the update and insertion earlier.
    h.db.update_entries(
        Some(vec![(MOCK_KEY_A.as_bytes().to_vec(), mock_value_a())]),
        Some(vec![MOCK_KEY_B.as_bytes().to_vec()]),
        op_recorder(&results),
    );
    h.content_db.update_callback(true);
    h.run_until_idle();
    assert_eq!(take(&results), vec![true]);

    h.db.load_all_entries(load_recorder(&loads));
    h.content_db.load_callback(true);
    h.run_until_idle();
    check_loaded(&loads, &[(MOCK_KEY_A, &mock_value_a())]);
}

/// `TestMaintenanceKeepSomeKeys`.
#[test]
fn test_maintenance_keep_some_keys() {
    let mut h = Harness::init();
    h.insert_content_and_verify(SPTD_TAB1_KEY, &sptd_tab1_value());
    h.insert_content_and_verify(SPTD_TAB2_KEY, &sptd_tab2_value());
    h.insert_content_and_verify(SPTD_TAB3_KEY, &sptd_tab3_value());
    h.insert_content_and_verify(MPTD_TAB1_KEY, &mptd_tab1_value());

    h.perform_maintenance(
        &[SPTD_TAB1_KEY, SPTD_TAB3_KEY],
        MATCHING_DATA_ID_FOR_MAINTENANCE,
    );
    // One entry, "2_SPTD", was orphaned and deleted.
    assert_eq!(
        h.histograms.samples(ORPHANED_DATA_COUNT_HISTOGRAM_NAME),
        vec![1]
    );

    h.verify_content(SPTD_TAB1_KEY, &sptd_tab1_value());
    h.verify_content(SPTD_TAB3_KEY, &sptd_tab3_value());
    h.verify_content(MPTD_TAB1_KEY, &mptd_tab1_value());
    h.verify_content_empty(SPTD_TAB2_KEY);
}

/// `TestMaintenanceKeepNoKeys`.
#[test]
fn test_maintenance_keep_no_keys() {
    let mut h = Harness::init();
    h.insert_content_and_verify(SPTD_TAB1_KEY, &sptd_tab1_value());
    h.insert_content_and_verify(SPTD_TAB2_KEY, &sptd_tab2_value());
    h.insert_content_and_verify(SPTD_TAB3_KEY, &sptd_tab3_value());
    h.insert_content_and_verify(MPTD_TAB1_KEY, &mptd_tab1_value());

    h.perform_maintenance(&[], MATCHING_DATA_ID_FOR_MAINTENANCE);

    h.verify_content(MPTD_TAB1_KEY, &mptd_tab1_value());
    h.verify_content_empty(SPTD_TAB1_KEY);
    h.verify_content_empty(SPTD_TAB2_KEY);
    h.verify_content_empty(SPTD_TAB3_KEY);
}

/// `TestMaintenanceNonMatchingDataId`.
#[test]
fn test_maintenance_non_matching_data_id() {
    let mut h = Harness::init();
    h.insert_content_and_verify(SPTD_TAB1_KEY, &sptd_tab1_value());
    h.insert_content_and_verify(SPTD_TAB2_KEY, &sptd_tab2_value());
    h.insert_content_and_verify(SPTD_TAB3_KEY, &sptd_tab3_value());
    h.insert_content_and_verify(MPTD_TAB1_KEY, &mptd_tab1_value());

    h.perform_maintenance(
        &[SPTD_TAB1_KEY, SPTD_TAB3_KEY],
        NON_MATCHING_DATA_ID_FOR_MAINTENANCE,
    );

    h.verify_content(SPTD_TAB1_KEY, &sptd_tab1_value());
    h.verify_content(SPTD_TAB2_KEY, &sptd_tab2_value());
    h.verify_content(SPTD_TAB3_KEY, &sptd_tab3_value());
    h.verify_content(MPTD_TAB1_KEY, &mptd_tab1_value());
}
