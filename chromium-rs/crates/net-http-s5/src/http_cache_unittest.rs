// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests from `net/http/http_cache_unittest.cc` that need a disk cache but no
//! transaction, with the parts of `MockDiskCache` that they use. The tests
//! after "Not in C++" are for damaged data and for the order of callbacks.

use super::tests::{test_deps, NoSuffixes};
use super::*;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::load_flags::LOAD_NORMAL;
use net_base_s2::net_error_list::{
    ERR_CACHE_DOOM_FAILURE, ERR_CACHE_OPEN_FAILURE, ERR_CACHE_OPEN_OR_CREATE_FAILURE,
    ERR_NOT_IMPLEMENTED,
};
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
use net_base_s4::io_buffer::IOBuffer;
use net_http_s4::disk_cache::{
    BackendIterator, EntryResultCallback, GetEntryCountCallback, RangeResult, RangeResultCallback,
};

const URL: &str = "http://www.google.com/";

/// What `MockDiskCache` and its entries share with the test.
#[derive(Default)]
struct Disk {
    /// The entries by key, with whether each is doomed.
    entries: BTreeMap<Vec<u8>, Rc<Cell<bool>>>,
    /// `CallbackLater`: the callbacks that the message loop would run.
    later: VecDeque<Box<dyn FnOnce()>>,
    /// `set_force_fail_callback_later`.
    force_fail_callback_later: bool,
    max_bytes: i64,
    /// `ERR_IO_PENDING` for the backend itself (`set_callback_later`).
    backend_later: bool,
    backend_callback: Option<BackendResultCallback>,
    closed: usize,
}

type DiskRef = Rc<RefCell<Disk>>;

/// `base::RunLoop().RunUntilIdle()`.
fn run_until_idle(disk: &DiskRef) {
    loop {
        let next = disk.borrow_mut().later.pop_front();
        match next {
            Some(callback) => callback(),
            None => return,
        }
    }
}

/// A task runner that posts to the message loop of the test.
struct LaterTaskRunner(DiskRef);

impl TaskRunner for LaterTaskRunner {
    fn post_task(&self, _priority: RequestPriority, task: Box<dyn FnOnce()>) {
        self.0.borrow_mut().later.push_back(task);
    }
}

struct MockDiskEntry {
    disk: DiskRef,
    key: Vec<u8>,
    doomed: Rc<Cell<bool>>,
}

impl Entry for MockDiskEntry {
    fn doom(&mut self) {
        self.doomed.set(true);
    }
    fn close(&mut self) {
        self.disk.borrow_mut().closed += 1;
    }
    fn get_key(&self) -> Vec<u8> {
        self.key.clone()
    }
    fn get_last_used(&self) -> Time {
        Time::default()
    }
    fn get_data_size(&self, _index: i32) -> i64 {
        0
    }
    fn read_data(
        &mut self,
        _index: i32,
        _offset: i64,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        ERR_NOT_IMPLEMENTED
    }
    fn write_data(
        &mut self,
        _index: i32,
        _offset: i64,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: CompletionOnceCallback,
        _truncate: bool,
    ) -> i32 {
        ERR_NOT_IMPLEMENTED
    }
    fn read_sparse_data(
        &mut self,
        _offset: i64,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        ERR_NOT_IMPLEMENTED
    }
    fn write_sparse_data(
        &mut self,
        _offset: i64,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        ERR_NOT_IMPLEMENTED
    }
    fn get_available_range(
        &mut self,
        _offset: i64,
        _len: i32,
        _callback: RangeResultCallback,
    ) -> RangeResult {
        RangeResult::default()
    }
    fn could_be_sparse(&self) -> bool {
        false
    }
    fn cancel_sparse_io(&mut self) {}
    fn ready_for_sparse_io(&mut self, _callback: CompletionOnceCallback) -> Error {
        ERR_NOT_IMPLEMENTED
    }
    fn set_last_used_time_for_test(&mut self, _time: Time) {}
}

struct NotImplementedIterator;

impl BackendIterator for NotImplementedIterator {
    fn open_next_entry(&mut self, _callback: EntryResultCallback) -> EntryResult {
        EntryResult::make_error(ERR_NOT_IMPLEMENTED)
    }
}

/// `MockDiskCache`.
struct MockDiskCache {
    disk: DiskRef,
}

impl MockDiskCache {
    fn entry(&self, key: &[u8], doomed: &Rc<Cell<bool>>) -> Box<dyn Entry> {
        Box::new(MockDiskEntry {
            disk: self.disk.clone(),
            key: key.to_vec(),
            doomed: doomed.clone(),
        })
    }

    /// `CallbackLater`.
    fn later(&self, result: EntryResult, callback: EntryResultCallback) -> EntryResult {
        self.disk
            .borrow_mut()
            .later
            .push_back(Box::new(move || callback(result)));
        EntryResult::make_error(ERR_IO_PENDING)
    }

    fn force_fail(&self) -> bool {
        self.disk.borrow().force_fail_callback_later
    }
}

impl Backend for MockDiskCache {
    fn get_cache_type(&self) -> CacheType {
        CacheType::DiskCache
    }
    fn get_entry_count(&self, _callback: GetEntryCountCallback) -> Result<i32, Error> {
        Ok(self.disk.borrow().entries.len() as i32)
    }
    fn open_or_create_entry(
        &mut self,
        key: &[u8],
        priority: RequestPriority,
        callback: EntryResultCallback,
    ) -> EntryResult {
        if self.force_fail() {
            return self.later(
                EntryResult::make_error(ERR_CACHE_OPEN_OR_CREATE_FAILURE),
                callback,
            );
        }
        let exists = self
            .disk
            .borrow()
            .entries
            .get(key)
            .is_some_and(|doomed| !doomed.get());
        if exists {
            self.open_entry(key, priority, callback)
        } else {
            self.create_entry(key, priority, callback)
        }
    }
    fn open_entry(
        &mut self,
        key: &[u8],
        _priority: RequestPriority,
        callback: EntryResultCallback,
    ) -> EntryResult {
        if self.force_fail() {
            return self.later(EntryResult::make_error(ERR_CACHE_OPEN_FAILURE), callback);
        }
        let found = self.disk.borrow().entries.get(key).cloned();
        match found.filter(|doomed| !doomed.get()) {
            Some(doomed) => {
                self.later(EntryResult::make_opened(self.entry(key, &doomed)), callback)
            }
            None => EntryResult::make_error(ERR_CACHE_OPEN_FAILURE),
        }
    }
    fn create_entry(
        &mut self,
        key: &[u8],
        _priority: RequestPriority,
        callback: EntryResultCallback,
    ) -> EntryResult {
        if self.force_fail() {
            return self.later(EntryResult::make_error(ERR_CACHE_CREATE_FAILURE), callback);
        }
        let found = self.disk.borrow().entries.get(key).cloned();
        if found.is_some_and(|doomed| !doomed.get()) {
            return EntryResult::make_error(ERR_CACHE_CREATE_FAILURE);
        }
        let doomed = Rc::new(Cell::new(false));
        self.disk
            .borrow_mut()
            .entries
            .insert(key.to_vec(), doomed.clone());
        self.later(
            EntryResult::make_created(self.entry(key, &doomed)),
            callback,
        )
    }
    fn doom_entry(
        &mut self,
        key: &[u8],
        _priority: RequestPriority,
        callback: CompletionOnceCallback,
    ) -> Error {
        let mut disk = self.disk.borrow_mut();
        let result = if disk.force_fail_callback_later {
            ERR_CACHE_DOOM_FAILURE
        } else {
            disk.entries.remove(key);
            OK
        };
        disk.later.push_back(Box::new(move || callback(result)));
        ERR_IO_PENDING
    }
    fn doom_all_entries(&mut self, _callback: CompletionOnceCallback) -> Error {
        ERR_NOT_IMPLEMENTED
    }
    fn doom_entries_between(
        &mut self,
        _initial_time: Time,
        _end_time: Time,
        _callback: CompletionOnceCallback,
    ) -> Error {
        ERR_NOT_IMPLEMENTED
    }
    fn doom_entries_since(
        &mut self,
        _initial_time: Time,
        _callback: CompletionOnceCallback,
    ) -> Error {
        ERR_NOT_IMPLEMENTED
    }
    fn calculate_size_of_all_entries(&mut self, _callback: Box<dyn FnOnce(i64)>) -> i64 {
        i64::from(ERR_NOT_IMPLEMENTED)
    }
    fn create_iterator(&mut self) -> Box<dyn BackendIterator> {
        Box::new(NotImplementedIterator)
    }
    fn get_stats(&mut self, _stats: &mut Vec<(Vec<u8>, Vec<u8>)>) {}
    fn on_external_cache_hit(&mut self, _key: &[u8]) {}
    fn max_file_size(&self) -> i64 {
        0
    }
    fn set_max_bytes(&mut self, max_bytes: i64) {
        self.disk.borrow_mut().max_bytes = max_bytes;
    }
    fn get_max_bytes_for_testing(&self) -> i64 {
        self.disk.borrow().max_bytes
    }
}

/// `MockBackendFactory`.
struct MockBackendFactory {
    disk: DiskRef,
    /// The answer of `HasExistingFileToLoad`. `None` keeps the callback.
    has_file: Option<bool>,
    check: CheckSlot,
}

type CheckSlot = Rc<RefCell<Option<Box<dyn FnOnce(bool)>>>>;

fn backend_result(disk: &DiskRef) -> BackendResult {
    BackendResult {
        net_error: OK,
        backend: Some(Box::new(MockDiskCache { disk: disk.clone() })),
    }
}

impl BackendFactory for MockBackendFactory {
    fn create_backend(
        &mut self,
        _net_log: Option<Rc<NetLog>>,
        callback: BackendResultCallback,
    ) -> BackendResult {
        if self.disk.borrow().backend_later {
            self.disk.borrow_mut().backend_callback = Some(callback);
            return BackendResult {
                net_error: ERR_IO_PENDING,
                backend: None,
            };
        }
        backend_result(&self.disk)
    }
    fn get_cache_type(&self) -> Option<CacheType> {
        Some(CacheType::DiskCache)
    }
    fn has_existing_file_to_load(&self, callback: Box<dyn FnOnce(bool)>) {
        match self.has_file {
            Some(has_file) => callback(has_file),
            None => *self.check.borrow_mut() = Some(callback),
        }
    }
    fn set_max_bytes(&mut self, max_bytes: i32) {
        self.disk.borrow_mut().max_bytes = i64::from(max_bytes);
    }
}

/// `factory->CompleteCreateBackend()`.
fn complete_create_backend(disk: &DiskRef) {
    let callback = disk.borrow_mut().backend_callback.take();
    callback.expect("the backend is being made")(backend_result(disk));
}

fn deps_with(disk: &DiskRef, has_file: Option<bool>, check: &CheckSlot) -> HttpCacheDeps {
    test_deps(Box::new(MockBackendFactory {
        disk: disk.clone(),
        has_file,
        check: check.clone(),
    }))
}

fn mock_deps(disk: &DiskRef) -> HttpCacheDeps {
    deps_with(disk, Some(false), &CheckSlot::default())
}

/// `MockHttpCache` after `cache.backend()`.
fn cache_with_backend(disk: &DiskRef) -> HttpCache {
    let cache = HttpCache::new(mock_deps(disk));
    assert_eq!(cache.get_backend(Box::new(|_| ())).0, OK);
    cache
}

type Hook = RefCell<Option<Box<dyn FnOnce()>>>;

/// A transaction that keeps the results of `SetCacheIOCallBackForTest`.
struct TestTransaction {
    id: u64,
    results: RefCell<Vec<Error>>,
    /// Runs in the first callback.
    hook: Hook,
}

impl TestTransaction {
    fn new(id: u64) -> Rc<Self> {
        Rc::new(Self {
            id,
            results: RefCell::default(),
            hook: Hook::default(),
        })
    }
}

impl CacheTransaction for TestTransaction {
    fn id(&self) -> u64 {
        self.id
    }
    fn key(&self) -> Vec<u8> {
        Vec::new()
    }
    fn priority(&self) -> RequestPriority {
        RequestPriority::Lowest
    }
    fn method(&self) -> String {
        "GET".to_owned()
    }
    fn mode(&self) -> TransactionMode {
        TransactionMode::READ_WRITE
    }
    fn partial(&self) -> bool {
        false
    }
    fn is_truncated(&self) -> bool {
        false
    }
    fn response_info(&self) -> Option<Rc<HttpResponseInfo>> {
        None
    }
    fn cache_io_callback(&self, result: Error) {
        self.results.borrow_mut().push(result);
        let hook = self.hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
    }
    fn reset_cache_pending_state(&self) {}
    fn cancel_entry_lock_timeout(&self) {}
    fn write_mode_transaction_about_to_become_reader(&self) {}
    fn set_validating_cannot_proceed(&self) {}
}

#[derive(Clone, Copy)]
enum Op {
    Open,
    OpenOrCreate,
    Create,
    Doom,
}

/// Starts `op` on the key of [`URL`]. Like in the tests, it must not end now.
fn start(cache: &HttpCache, op: Op, transaction: &Rc<TestTransaction>) -> EntrySlot {
    let slot = EntrySlot::default();
    let key = format!("1/0/{URL}");
    let key = key.as_bytes();
    let trans: TransactionRef = transaction.clone();
    let entry = slot.clone();
    let rv = cache.weak_handle().with(|state| match op {
        Op::Open => state.open_entry(key, entry, trans),
        Op::OpenOrCreate => state.open_or_create_entry(key, entry, trans),
        Op::Create => state.create_entry(key, entry, trans),
        Op::Doom => state.doom_entry(key, Some(trans)),
    });
    assert_eq!(rv, Some(ERR_IO_PENDING));
    slot
}

/// Queues two operations and waits for both. `fail_first` makes the disk
/// cache fail the first one. Returns the results and the entries.
fn run_two(fail_first: bool, first: Op, second: Op) -> (Vec<Error>, EntrySlot, EntrySlot) {
    let disk = DiskRef::default();
    let cache = cache_with_backend(&disk);
    let transaction = TestTransaction::new(1);
    disk.borrow_mut().force_fail_callback_later = fail_first;
    let entry1 = start(&cache, first, &transaction);
    disk.borrow_mut().force_fail_callback_later = false;
    let entry2 = start(&cache, second, &transaction);
    run_until_idle(&disk);
    let results = transaction.results.borrow().clone();
    (results, entry1, entry2)
}

fn is_null(slot: &EntrySlot) -> bool {
    slot.borrow().is_none()
}

fn same_entry(a: &EntrySlot, b: &EntrySlot) -> bool {
    match (&*a.borrow(), &*b.borrow()) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}

#[test]
fn failed_doom_followed_by_open() {
    let (results, _, entry1) = run_two(true, Op::Doom, Op::Open);
    assert_eq!(results, [ERR_CACHE_DOOM_FAILURE, ERR_CACHE_DOOM_FAILURE]);
    assert!(is_null(&entry1));
}

#[test]
fn failed_doom_followed_by_create() {
    let (results, _, entry1) = run_two(true, Op::Doom, Op::Create);
    assert_eq!(results, [ERR_CACHE_DOOM_FAILURE, ERR_CACHE_RACE]);
    assert!(is_null(&entry1));
}

#[test]
fn failed_doom_followed_by_doom() {
    let (results, _, _) = run_two(true, Op::Doom, Op::Doom);
    assert_eq!(results, [ERR_CACHE_DOOM_FAILURE, ERR_CACHE_RACE]);
}

#[test]
fn failed_open_followed_by_create() {
    let (results, entry1, entry2) = run_two(true, Op::Open, Op::Create);
    assert_eq!(results, [ERR_CACHE_OPEN_FAILURE, ERR_CACHE_RACE]);
    assert!(is_null(&entry1) && is_null(&entry2));
}

#[test]
fn failed_create_followed_by_open() {
    let (results, entry1, entry2) = run_two(true, Op::Create, Op::Open);
    assert_eq!(results, [ERR_CACHE_CREATE_FAILURE, ERR_CACHE_RACE]);
    assert!(is_null(&entry1) && is_null(&entry2));
}

#[test]
fn failed_create_followed_by_create() {
    let (results, entry1, entry2) = run_two(true, Op::Create, Op::Create);
    assert_eq!(
        results,
        [ERR_CACHE_CREATE_FAILURE, ERR_CACHE_CREATE_FAILURE]
    );
    assert!(is_null(&entry1) && is_null(&entry2));
}

#[test]
fn create_followed_by_create() {
    let (results, entry1, entry2) = run_two(false, Op::Create, Op::Create);
    assert_eq!(results, [OK, ERR_CACHE_CREATE_FAILURE]);
    assert!(!is_null(&entry1) && is_null(&entry2));
}

#[test]
fn operation_followed_by_doom() {
    let (results, _, _) = run_two(false, Op::Create, Op::Doom);
    assert_eq!(results, [OK, ERR_CACHE_RACE]);
}

#[test]
fn create_followed_by_open_or_create() {
    let (results, entry1, entry2) = run_two(false, Op::Create, Op::OpenOrCreate);
    assert_eq!(results, [OK, OK]);
    assert!(same_entry(&entry1, &entry2));
}

#[test]
fn failed_create_followed_by_open_or_create() {
    let (results, entry1, entry2) = run_two(true, Op::Create, Op::OpenOrCreate);
    assert_eq!(results, [ERR_CACHE_CREATE_FAILURE, ERR_CACHE_RACE]);
    assert!(is_null(&entry1) && is_null(&entry2));
}

#[test]
fn open_followed_by_open_or_create() {
    let disk = DiskRef::default();
    let cache = cache_with_backend(&disk);
    let transaction = TestTransaction::new(1);
    // First, create and close an entry so we can open it.
    let entry0 = start(&cache, Op::Create, &transaction);
    run_until_idle(&disk);
    assert_eq!(*transaction.results.borrow(), [OK]);
    assert!(!is_null(&entry0));
    entry0.borrow_mut().take();
    assert_eq!(disk.borrow().closed, 1);

    let entry1 = start(&cache, Op::Open, &transaction);
    let entry2 = start(&cache, Op::OpenOrCreate, &transaction);
    run_until_idle(&disk);
    assert_eq!(*transaction.results.borrow(), [OK, OK, OK]);
    assert!(same_entry(&entry1, &entry2));
}

#[test]
fn failed_open_followed_by_open_or_create() {
    let (results, entry1, entry2) = run_two(true, Op::Open, Op::OpenOrCreate);
    assert_eq!(results, [ERR_CACHE_OPEN_FAILURE, ERR_CACHE_RACE]);
    assert!(is_null(&entry1) && is_null(&entry2));
}

#[test]
fn open_or_create_followed_by_create() {
    let (results, entry1, entry2) = run_two(false, Op::OpenOrCreate, Op::Create);
    assert_eq!(results, [OK, ERR_CACHE_CREATE_FAILURE]);
    assert!(!is_null(&entry1) && is_null(&entry2));
}

#[test]
fn open_or_create_followed_by_open_or_create() {
    let (results, entry1, entry2) = run_two(false, Op::OpenOrCreate, Op::OpenOrCreate);
    assert_eq!(results, [OK, OK]);
    assert!(!is_null(&entry1) && !is_null(&entry2));
}

#[test]
fn failed_open_or_create_followed_by_open_or_create() {
    let (results, entry1, entry2) = run_two(true, Op::OpenOrCreate, Op::OpenOrCreate);
    assert_eq!(
        results,
        [
            ERR_CACHE_OPEN_OR_CREATE_FAILURE,
            ERR_CACHE_OPEN_OR_CREATE_FAILURE
        ]
    );
    assert!(is_null(&entry1) && is_null(&entry2));
}

fn url(text: &str) -> GURL {
    url_parse_s1::gurl(text)
}

fn origin(text: &str) -> Origin {
    Origin::create(&Url::default(), &url(text))
}

fn nik(top: &str, frame: &str) -> NetworkIsolationKey {
    let site = |text| SchemefulSite::from_url(&Url::default(), &NoSuffixes, &url(text));
    NetworkIsolationKey::new(
        site(top),
        site(frame),
        None,
        NetworkIsolationPartition::General,
    )
    .expect("a key without a nonce is valid")
}

/// `GenerateCacheKeyTestParams`. The URL is always `http://a.com/`.
#[derive(Default)]
struct KeyParams {
    name: &'static str,
    load_flags: i32,
    is_subframe_document_resource: bool,
    is_main_frame_navigation: bool,
    initiator: Option<Origin>,
    is_shared_resource: bool,
    network_isolation_key: Option<NetworkIsolationKey>,
    upload_data_identifier: i64,
    split_cache_by_credentials: bool,
    split_cache_by_nik: bool,
    /// The cache key and the partition key.
    expected: Option<(&'static str, &'static str)>,
}

/// `kGenerateCacheKeyTestParams`.
fn key_params() -> Vec<KeyParams> {
    vec![
        KeyParams {
            name: "NoSplitting",
            expected: Some(("1/0/http://a.com/", "1/0/")),
            ..Default::default()
        },
        KeyParams {
            name: "NoSplittingWithUploadData",
            upload_data_identifier: 123,
            expected: Some(("1/123/http://a.com/", "1/123/")),
            ..Default::default()
        },
        KeyParams {
            name: "SplitByCredentials_NoCookies",
            load_flags: LOAD_DO_NOT_SAVE_COOKIES,
            split_cache_by_credentials: true,
            expected: Some(("0/0/http://a.com/", "0/0/")),
            ..Default::default()
        },
        KeyParams {
            name: "SplitByCredentials_WithCookies",
            split_cache_by_credentials: true,
            expected: Some(("1/0/http://a.com/", "1/0/")),
            ..Default::default()
        },
        KeyParams {
            name: "SplitByNIK_Basic",
            network_isolation_key: Some(nik("http://b.com", "http://c.com")),
            split_cache_by_nik: true,
            expected: Some((
                "1/0/_dk_http://b.com http://c.com http://a.com/",
                "1/0/_dk_http://b.com http://c.com",
            )),
            ..Default::default()
        },
        KeyParams {
            name: "SplitByNIK_SharedResource",
            is_shared_resource: true,
            network_isolation_key: Some(nik("http://b.com", "http://c.com")),
            split_cache_by_nik: true,
            expected: Some(("1/0/http://a.com/", "1/0/")),
            ..Default::default()
        },
        KeyParams {
            name: "SplitByNIK_TransientNIK",
            network_isolation_key: Some(NetworkIsolationKey::create_transient_for_testing()),
            split_cache_by_nik: true,
            expected: None,
            ..Default::default()
        },
        KeyParams {
            name: "SplitByNIK_SubframeDocument",
            is_subframe_document_resource: true,
            network_isolation_key: Some(nik("http://b.com", "http://c.com")),
            split_cache_by_nik: true,
            expected: Some((
                "1/0/_dk_s_http://b.com http://c.com http://a.com/",
                "1/0/_dk_s_http://b.com http://c.com",
            )),
            ..Default::default()
        },
        KeyParams {
            name: "SplitByCrossSiteNav_SameSite",
            is_main_frame_navigation: true,
            initiator: Some(origin("http://b.a.com")),
            network_isolation_key: Some(nik("http://c.com", "http://d.com")),
            split_cache_by_nik: true,
            expected: Some((
                "1/0/_dk_http://c.com http://d.com http://a.com/",
                "1/0/_dk_http://c.com http://d.com",
            )),
            ..Default::default()
        },
        KeyParams {
            name: "SplitByCrossSiteNav_CrossSite",
            is_main_frame_navigation: true,
            initiator: Some(origin("http://b.com")),
            network_isolation_key: Some(nik("http://c.com", "http://d.com")),
            split_cache_by_nik: true,
            expected: Some((
                "1/0/_dk_cn_http://c.com http://d.com http://a.com/",
                "1/0/_dk_cn_http://c.com http://d.com",
            )),
            ..Default::default()
        },
    ]
}

impl KeyParams {
    fn features(&self) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(
            &SPLIT_CACHE_BY_INCLUDE_CREDENTIALS,
            self.split_cache_by_credentials,
        );
        features.set_enabled(
            &SPLIT_CACHE_BY_NETWORK_ISOLATION_KEY,
            self.split_cache_by_nik,
        );
        features
    }

    /// `GenerateRequestFromTestParams`, with the upload data identifier.
    fn request(&self) -> (Option<i64>, HttpRequestInfo) {
        let mut request = HttpRequestInfo {
            url: url("http://a.com/"),
            method: "GET".to_owned(),
            load_flags: self.load_flags,
            is_subframe_document_resource: self.is_subframe_document_resource,
            is_main_frame_navigation: self.is_main_frame_navigation,
            initiator: self.initiator.clone(),
            is_shared_resource: self.is_shared_resource,
            ..HttpRequestInfo::default()
        };
        if let Some(key) = &self.network_isolation_key {
            request.network_isolation_key = key.clone();
            request.network_anonymization_key =
                NetworkAnonymizationKey::create_from_network_isolation_key(key);
        }
        let upload = (self.upload_data_identifier != 0).then_some(self.upload_data_identifier);
        (upload, request)
    }

    fn expected_key(&self) -> Option<Vec<u8>> {
        self.expected.map(|(key, _)| key.as_bytes().to_vec())
    }

    fn expected_partition_key(&self) -> Option<Vec<u8>> {
        self.expected.map(|(_, key)| key.as_bytes().to_vec())
    }
}

#[test]
fn generate_cache_key_for_request_table() {
    // HttpCacheGenerateCacheKeyTest::GenerateCacheKeyForRequest
    for params in key_params() {
        let (upload, request) = params.request();
        assert_eq!(
            generate_cache_key_for_request(&request, upload, &params.features(), &NoSuffixes),
            params.expected_key(),
            "{}",
            params.name
        );
    }
}

#[test]
fn generate_cache_partition_key_for_request_table() {
    // HttpCacheGenerateCacheKeyTest::GenerateCachePartitionKeyForRequest
    for params in key_params() {
        let (upload, request) = params.request();
        assert_eq!(
            generate_cache_partition_key_for_request(
                &request,
                upload,
                &params.features(),
                &NoSuffixes
            ),
            params.expected_partition_key(),
            "{}",
            params.name
        );
    }
}

#[test]
fn generate_cache_key_table() {
    // HttpCacheGenerateCacheKeyTest::GenerateCacheKey
    for params in key_params() {
        let (upload_data_identifier, request) = params.request();
        for include_url in [true, false] {
            let input = CacheKeyInput {
                url: &request.url,
                load_flags: request.load_flags,
                network_isolation_key: &request.network_isolation_key,
                upload_data_identifier,
                is_subframe_document_resource: request.is_subframe_document_resource,
                is_mainframe_navigation: request.is_main_frame_navigation,
                is_shared_resource: request.is_shared_resource,
                initiator: request.initiator.clone(),
                include_url,
            };
            let expected = if include_url {
                params.expected_key()
            } else {
                params.expected_partition_key()
            };
            assert_eq!(
                generate_cache_key(&input, &params.features(), &NoSuffixes),
                expected,
                "{}",
                params.name
            );
        }
    }
}

#[test]
fn generate_cache_key_upload_data_identifier() {
    let url = url("http://example.com/");
    let nik = NetworkIsolationKey::default();
    for (upload_data_identifier, expected) in [
        (None, "1/0/http://example.com/"),
        (Some(0), "1/0/http://example.com/"),
        (Some(42), "1/42/http://example.com/"),
    ] {
        let input = CacheKeyInput {
            url: &url,
            load_flags: LOAD_NORMAL,
            network_isolation_key: &nik,
            upload_data_identifier,
            is_subframe_document_resource: false,
            is_mainframe_navigation: false,
            is_shared_resource: false,
            initiator: None,
            include_url: true,
        };
        assert_eq!(
            generate_cache_key(&input, &FeatureList::default(), &NoSuffixes),
            Some(expected.as_bytes().to_vec())
        );
    }
}

#[test]
fn split_cache_get_resource_url_from_http_cache_key() {
    // HttpSplitCacheKeyTest::GetResourceURLFromHttpCacheKey
    let mut features = FeatureList::default();
    features.set_enabled(&SPLIT_CACHE_BY_NETWORK_ISOLATION_KEY, true);
    for text in [
        "http://www.a.com/",
        "https://b.com/example.html",
        "http://example.com/Some Path/Some Leaf?some query",
    ] {
        // `ComputeCacheKey`.
        let request = HttpRequestInfo {
            url: url(text),
            network_isolation_key: nik("http://www.a.com", "http://www.a.com"),
            ..HttpRequestInfo::default()
        };
        let key = generate_cache_key_for_request(&request, None, &features, &NoSuffixes)
            .expect("the key is not transient");
        assert_eq!(get_resource_url_from_http_cache_key(&key), url(text).spec());
    }
}

/// The samples of `HttpCache.SetMaxBytes.BackendStartedOrStarting`.
fn started(histograms: &Histograms) -> Vec<i64> {
    histograms.samples("HttpCache.SetMaxBytes.BackendStartedOrStarting")
}

/// A cache whose factory has a size of 500, as in the `SetMaxBytes` tests.
fn max_bytes_cache(callback_later: bool) -> (DiskRef, Histograms, HttpCache) {
    let disk = DiskRef::default();
    disk.borrow_mut().max_bytes = 500;
    disk.borrow_mut().backend_later = callback_later;
    let deps = mock_deps(&disk);
    let histograms = deps.histograms.clone();
    (disk, histograms, HttpCache::new(deps))
}

fn backend_max_bytes(cache: &HttpCache) -> i64 {
    let backend = cache.get_current_backend().expect("there is a backend");
    let max_bytes = backend.borrow().get_max_bytes_for_testing();
    max_bytes
}

#[test]
fn set_max_bytes_before_init_without_forced_init() {
    let (_disk, histograms, cache) = max_bytes_cache(false);
    cache.set_max_bytes(1000, false);
    assert_eq!(started(&histograms), [0]);
    // Backend should not be created yet.
    assert!(cache.get_current_backend().is_none());
    // Force initialization now by calling GetBackend.
    assert_eq!(cache.get_backend(Box::new(|_| ())).0, OK);
    assert_eq!(backend_max_bytes(&cache), 1000);
}

#[test]
fn set_max_bytes_before_init_with_forced_init() {
    let (_disk, histograms, cache) = max_bytes_cache(false);
    cache.set_max_bytes(1000, true);
    assert_eq!(started(&histograms), [0]);
    // Backend should be created immediately.
    assert_eq!(backend_max_bytes(&cache), 1000);
}

#[test]
fn set_max_bytes_after_init_without_forced_init() {
    let (_disk, histograms, cache) = max_bytes_cache(false);
    assert_eq!(cache.get_backend(Box::new(|_| ())).0, OK);
    cache.set_max_bytes(1000, false);
    assert_eq!(started(&histograms), [1]);
    assert_eq!(backend_max_bytes(&cache), 1000);
}

#[test]
fn set_max_bytes_after_init_with_forced_init() {
    let (_disk, histograms, cache) = max_bytes_cache(false);
    assert_eq!(cache.get_backend(Box::new(|_| ())).0, OK);
    cache.set_max_bytes(1000, true);
    assert_eq!(started(&histograms), [1]);
    assert_eq!(backend_max_bytes(&cache), 1000);
}

fn set_max_bytes_during_init(force_initialization: bool) {
    let (disk, histograms, cache) = max_bytes_cache(true);
    let result = Rc::new(Cell::new(None));
    let seen = result.clone();
    let rv = cache.get_backend(Box::new(move |result| seen.set(Some(result.0))));
    assert_eq!(rv.0, ERR_IO_PENDING);
    cache.set_max_bytes(1000, force_initialization);
    assert_eq!(started(&histograms), [1]);
    // The factory of this test already knows the size, so reset it. The
    // backend must get it from the callback.
    disk.borrow_mut().max_bytes = 500;
    complete_create_backend(&disk);
    assert_eq!(result.get(), Some(OK));
    assert_eq!(backend_max_bytes(&cache), 1000);
}

#[test]
fn set_max_bytes_during_init_without_forced_init() {
    set_max_bytes_during_init(false);
}

#[test]
fn set_max_bytes_during_init_with_forced_init() {
    set_max_bytes_during_init(true);
}

#[test]
fn set_max_bytes_zero_before_init() {
    let (_disk, histograms, cache) = max_bytes_cache(false);
    cache.set_max_bytes(0, false);
    assert_eq!(started(&histograms), [0]);
    assert_eq!(cache.get_backend(Box::new(|_| ())).0, OK);
    // Internally converts to 1 to avoid confusion with the special 0 value
    // that means "pick a default".
    assert_eq!(backend_max_bytes(&cache), 1);
}

#[test]
fn set_max_bytes_zero_after_init() {
    let (_disk, histograms, cache) = max_bytes_cache(false);
    assert_eq!(cache.get_backend(Box::new(|_| ())).0, OK);
    cache.set_max_bytes(0, true);
    assert_eq!(started(&histograms), [1]);
    assert_eq!(backend_max_bytes(&cache), 1);
}

fn filter_for_origin(text: &str) -> InvalidationFilter {
    InvalidationFilter {
        begin_time: Time::default(),
        end_time: Time::MAX,
        filter_type: UrlFilterType::TrueIfMatches,
        origins: BTreeSet::from([origin(text)]),
        domains: BTreeSet::new(),
        was_loaded_from_disk: false,
    }
}

#[test]
fn invalidation_filter_cap() {
    let mut deps = mock_deps(&DiskRef::default());
    deps.features.set_enabled(&LOGICAL_CLEAR_HTTP_CACHE, true);
    deps.features.set_param(
        &LOGICAL_CLEAR_HTTP_CACHE,
        LOGICAL_CLEAR_HTTP_CACHE_MAX_FILTERS.name,
        "5",
    );
    let histograms = deps.histograms.clone();
    let cache = HttpCache::new(deps);
    let time = |us| Time::from_origin(chromium_base::time::TimeDelta::from_micros(us));
    for i in 0..10 {
        cache.add_invalidation_filter(InvalidationFilter {
            begin_time: time(i + 1),
            origins: BTreeSet::new(),
            ..filter_for_origin(URL)
        });
    }
    assert_eq!(cache.get_invalidation_filter_count_for_testing(), 5);
    let filters = cache.invalidation_filters();
    assert_eq!(filters.len(), 5);
    assert!(filters[0].begin_time == time(6));
    let counts =
        histograms.samples("Net.HttpCache.LogicalInvalidation.ActiveFilterCountOnAddition");
    assert_eq!(counts.len(), 10);
    let evicted = histograms.samples("Net.HttpCache.LogicalInvalidation.FilterCapEvicted");
    assert_eq!(evicted, [0, 0, 0, 0, 0, 1, 1, 1, 1, 1]);
}

// Not in C++.

/// Puts an entry with `key` on the disk, adds a filter for `http://a.com/` and
/// opens the entry. Returns the result and whether the entry was doomed.
fn open_after_clear(key: &[u8]) -> (Error, bool) {
    let disk = DiskRef::default();
    let doomed = Rc::new(Cell::new(false));
    disk.borrow_mut()
        .entries
        .insert(key.to_vec(), doomed.clone());
    let mut deps = mock_deps(&disk);
    deps.features.set_enabled(&LOGICAL_CLEAR_HTTP_CACHE, true);
    let cache = HttpCache::new(deps);
    assert_eq!(cache.get_backend(Box::new(|_| ())).0, OK);
    cache.add_invalidation_filter(filter_for_origin("http://a.com/"));
    let transaction = TestTransaction::new(1);
    let trans: TransactionRef = transaction.clone();
    let slot = EntrySlot::default();
    let rv = cache
        .weak_handle()
        .with(|state| state.open_entry(key, slot, trans));
    assert_eq!(rv, Some(ERR_IO_PENDING));
    run_until_idle(&disk);
    let result = transaction.results.borrow()[0];
    (result, doomed.get())
}

#[test]
fn damaged_keys_do_not_escape_a_cache_clear() {
    assert_eq!(
        open_after_clear(b"1/0/http://a.com/"),
        (ERR_CACHE_RACE, true)
    );
    assert_eq!(open_after_clear(b"1/0/http://b.com/"), (OK, false));
    // The path is not UTF-8. C++ still finds the origin.
    assert_eq!(
        open_after_clear(b"1/0/http://a.com/\xff\xfe"),
        (ERR_CACHE_RACE, true)
    );
    // Without a URL, the filter cannot match.
    for key in [
        &b"\xff"[..],
        b"1/0/",
        b"1/0/_dk_",
        b"1/0/_dk_\xff \x00",
        b"///",
    ] {
        assert_eq!(open_after_clear(key), (OK, false), "{key:?}");
    }
}

#[test]
fn a_callback_that_dooms_the_entry_restarts_the_waiting_items() {
    let disk = DiskRef::default();
    let cache = cache_with_backend(&disk);
    let first = TestTransaction::new(1);
    let second = TestTransaction::new(2);
    let third = TestTransaction::new(3);
    let entry1 = start(&cache, Op::Create, &first);
    let entry2 = start(&cache, Op::Open, &second);
    let entry3 = start(&cache, Op::Open, &third);
    let handle = cache.weak_handle();
    *first.hook.borrow_mut() = Some(Box::new(move || {
        let key = format!("1/0/{URL}");
        assert_eq!(
            handle.with(|state| state.doom_entry(key.as_bytes(), None)),
            Some(OK)
        );
    }));
    run_until_idle(&disk);
    assert_eq!(*first.results.borrow(), [OK]);
    assert_eq!(*second.results.borrow(), [ERR_CACHE_RACE]);
    assert_eq!(*third.results.borrow(), [ERR_CACHE_RACE]);
    assert!(!is_null(&entry1) && is_null(&entry2) && is_null(&entry3));
}

#[test]
fn a_cache_that_is_dropped_in_a_callback_stops() {
    // Like HttpCacheTest::DeleteCacheWaitingForBackend2, without the
    // transaction.
    let disk = DiskRef::default();
    disk.borrow_mut().backend_later = true;
    let mut deps = mock_deps(&disk);
    deps.task_runner = Rc::new(LaterTaskRunner(disk.clone()));
    let cache = HttpCache::new(deps);
    let handle = cache.weak_handle();
    let owner = Rc::new(RefCell::new(Some(cache)));
    let owner2 = owner.clone();
    let called = Rc::new(Cell::new(0));
    let (called1, called2) = (called.clone(), called.clone());
    let get = |callback: GetBackendCallback| {
        let owner = owner.borrow();
        let cache = owner.as_ref().expect("the cache is not dropped yet");
        cache.get_backend(callback).0
    };
    let rv = get(Box::new(move |_| {
        called1.set(called1.get() + 1);
        owner2.borrow_mut().take();
    }));
    assert_eq!(rv, ERR_IO_PENDING);
    let rv = get(Box::new(move |_| called2.set(called2.get() + 10)));
    assert_eq!(rv, ERR_IO_PENDING);
    assert!(handle.is_alive());
    complete_create_backend(&disk);
    run_until_idle(&disk);
    assert!(!handle.is_alive());
    assert!(handle.with(|_| ()).is_none());
    assert!(owner.borrow().is_none());
    assert_eq!(called.get(), 1);
}

#[test]
fn a_backend_that_comes_after_the_cache_is_dropped() {
    // Like HttpCacheTest::DeleteCacheWaitingForBackend.
    let disk = DiskRef::default();
    disk.borrow_mut().backend_later = true;
    let cache = HttpCache::new(mock_deps(&disk));
    let called = Rc::new(Cell::new(false));
    let seen = called.clone();
    cache.get_backend(Box::new(move |_| seen.set(true)));
    drop(cache);
    complete_create_backend(&disk);
    assert!(!called.get());
}

#[test]
fn a_cache_without_a_factory_has_no_backend() {
    let mut deps = mock_deps(&DiskRef::default());
    deps.backend_factory = None;
    let cache = HttpCache::new(deps);
    assert_eq!(cache.get_backend(Box::new(|_| ())).0, ERR_FAILED);
    for _ in 0..2 {
        let rv = cache.weak_handle().with(|state| state.create_backend(None));
        assert_eq!(rv, Some(ERR_FAILED));
    }
}

/// Makes a cache with the early start of the backend, with the disk check.
fn early_cache(has_file: Option<bool>, check: &CheckSlot) -> (Histograms, HttpCache) {
    let mut deps = deps_with(&DiskRef::default(), has_file, check);
    let feature = &HTTP_CACHE_INITIALIZE_DISK_CACHE_BACKEND_EARLY;
    deps.features.set_enabled(feature, true);
    deps.features.set_param(feature, "check_disk", "true");
    let histograms = deps.histograms.clone();
    (histograms, HttpCache::new(deps))
}

#[test]
fn early_start_depends_on_the_files() {
    for has_file in [true, false] {
        let (histograms, cache) = early_cache(Some(has_file), &CheckSlot::default());
        assert_eq!(cache.get_current_backend().is_some(), has_file);
        assert_eq!(
            histograms.samples("HttpCache.CreateBackendEarly"),
            [i64::from(has_file)]
        );
    }
    // The answer comes after the cache is gone.
    let check = CheckSlot::default();
    let (histograms, cache) = early_cache(None, &check);
    drop(cache);
    let callback = check.borrow_mut().take().expect("the check was started");
    callback(true);
    assert_eq!(histograms.samples("HttpCache.CreateBackendEarly"), [0]);
}

#[test]
fn a_negative_no_store_size_means_no_limit() {
    for (size, expected) in [("-1", true), ("0", false), ("1", false), ("2", true)] {
        let mut deps = mock_deps(&DiskRef::default());
        let feature = AVOID_ENTRY_CREATION_FOR_NO_STORE_CACHE_SIZE.feature;
        deps.features.set_enabled(feature, true);
        deps.features.set_param(
            feature,
            AVOID_ENTRY_CREATION_FOR_NO_STORE_CACHE_SIZE.name,
            size,
        );
        let cache = HttpCache::new(deps);
        cache.mark_key_no_store(b"a");
        cache.mark_key_no_store(b"b");
        assert_eq!(cache.did_key_lead_to_no_store_response(b"a"), expected);
    }
}
