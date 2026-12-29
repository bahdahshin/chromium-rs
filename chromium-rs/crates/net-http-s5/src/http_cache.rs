// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_cache.{h,cc}`.
//!
//! The cache keeps its state in one `CacheState` behind an `Rc<RefCell<_>>`.
//! Work from the disk cache, from the writers and from the caller is sent to
//! the cache through a `CacheHandle`. If the state is busy, the work is queued
//! and runs when the current operation ends. Transaction callbacks and posted
//! tasks run outside the borrow, so a callback that calls back into the cache
//! does not panic.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s2::load_flags::LOAD_DO_NOT_SAVE_COOKIES;
use net_base_s2::net_error_list::{
    Error, ERR_CACHE_CREATE_FAILURE, ERR_CACHE_RACE, ERR_FAILED, ERR_IO_PENDING, OK,
};
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::features::{
    AVOID_ENTRY_CREATION_FOR_NO_STORE_CACHE_SIZE, HTTP_CACHE_NO_VARY_SEARCH,
    HTTP_CACHE_NO_VARY_SEARCH_CACHE_MAX_ENTRIES, LOGICAL_CLEAR_HTTP_CACHE,
    LOGICAL_CLEAR_HTTP_CACHE_DOOM_ACTIVE_ENTRIES_AND_CAP_END_TIME,
    LOGICAL_CLEAR_HTTP_CACHE_MAX_FILTERS, NET_TASK_SCHEDULER_HTTP_CACHE,
    SPLIT_CACHE_BY_INCLUDE_CREDENTIALS, SPLIT_CACHE_BY_NETWORK_ISOLATION_KEY,
};
use net_base_s3::load_states::LoadState;
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use net_base_s4::cache_type::{BackendType, CacheType};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_http_9::http_cookie_indices::Sha256;
use net_http_s4::cache_encryption_delegate::CacheEncryptionDelegate;
use net_http_s4::disk_cache::{
    create_cache_backend, Backend, BackendFileOperations, BackendFileOperationsFactory,
    BackendResult, BackendResultCallback, DiskCacheEnv, Entry, EntryResult, ResetHandling,
    TrivialFileOperations,
};
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s4::http_response_info::{HttpResponseInfo, HttpResponseInfoDeps};
use net_log_s1::net_log::NetLog;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::does_url_match_filter::{does_url_match_filter, UrlFilterType};

/// `HttpCache::kPrefetchReuseMins`.
pub const PREFETCH_REUSE_MINS: i32 = 5;

/// `HttpCache::kResponseInfoIndex`.
pub const RESPONSE_INFO_INDEX: usize = 0;
/// `HttpCache::kResponseContentIndex`.
pub const RESPONSE_CONTENT_INDEX: usize = 1;
/// `HttpCache::kDeprecatedMetadataIndex`.
pub const DEPRECATED_METADATA_INDEX: usize = 2;
/// `HttpCache::kNumCacheEntryDataIndices`.
pub const NUM_CACHE_ENTRY_DATA_INDICES: usize = 3;

/// `HttpCache::kDoubleKeyPrefix`.
pub const DOUBLE_KEY_PREFIX: &[u8] = b"_dk_";
/// `HttpCache::kDoubleKeySeparator`.
pub const DOUBLE_KEY_SEPARATOR: &[u8] = b" ";
/// `HttpCache::kSubframeDocumentResourcePrefix`.
pub const SUBFRAME_DOCUMENT_RESOURCE_PREFIX: &[u8] = b"s_";
/// `HttpCache::kCrossSiteMainFrameNavigationPrefix`.
pub const CROSS_SITE_MAIN_FRAME_NAVIGATION_PREFIX: &[u8] = b"cn_";

/// `base::FeatureList` entry `HttpCacheInitializeDiskCacheBackendEarly`. The C++
/// code defines it in `http_cache.cc`.
pub const HTTP_CACHE_INITIALIZE_DISK_CACHE_BACKEND_EARLY: Feature = Feature {
    name: "HttpCacheInitializeDiskCacheBackendEarly",
    enabled_by_default: false,
};

/// `kHttpCacheInitializeDiskCacheBackendEarlyCheckDisk`, a parameter of the
/// feature above.
pub const HTTP_CACHE_INITIALIZE_DISK_CACHE_BACKEND_EARLY_CHECK_DISK: FeatureParam<bool> =
    FeatureParam {
        feature: &HTTP_CACHE_INITIALIZE_DISK_CACHE_BACKEND_EARLY,
        name: "check_disk",
        default: false,
    };

thread_local! {
    // `g_init_cache` and `g_enable_split_cache`: process globals in C++. They
    // are per thread here.
    static G_INIT_CACHE: Cell<bool> = const { Cell::new(false) };
    static G_ENABLE_SPLIT_CACHE: Cell<bool> = const { Cell::new(false) };
}

/// `TransactionMode`: the `Transaction::Mode` bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransactionMode(pub u8);

impl TransactionMode {
    /// `Transaction::NONE`.
    pub const NONE: TransactionMode = TransactionMode(0);
    /// `Transaction::READ`.
    pub const READ: TransactionMode = TransactionMode(1);
    /// `Transaction::WRITE`.
    pub const WRITE: TransactionMode = TransactionMode(2);
    /// `Transaction::READ_WRITE`.
    pub const READ_WRITE: TransactionMode = TransactionMode(3);

    /// `mode & WRITE != 0`.
    pub fn has_write(self) -> bool {
        self.0 & Self::WRITE.0 != 0
    }
}

/// `HttpCache::Mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// `NORMAL`.
    #[default]
    Normal = 0,
    /// `DISABLE`.
    Disable,
}

/// `HttpCache::InvalidationFilterLoadResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidationFilterLoadResult {
    /// `kSuccess`.
    Success = 0,
    /// `kFileNotFound`.
    FileNotFound = 1,
    /// `kCorrupt`.
    Corrupt = 2,
}

/// `HttpCache::InvalidationFilterClearContext`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidationFilterClearContext {
    /// `kSameSession`.
    SameSession = 0,
    /// `kRecoveredAfterCrash`.
    RecoveredAfterCrash = 1,
}

/// `HttpCache::ParallelWritingPattern`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParallelWritingPattern {
    /// `PARALLEL_WRITING_NONE`.
    None = 0,
    /// `PARALLEL_WRITING_CREATE`.
    Create,
    /// `PARALLEL_WRITING_JOIN`.
    Join,
    /// `PARALLEL_WRITING_NOT_JOIN_RANGE`.
    NotJoinRange,
    /// `PARALLEL_WRITING_NOT_JOIN_METHOD_NOT_GET`.
    NotJoinMethodNotGet,
    /// `PARALLEL_WRITING_NOT_JOIN_READ_ONLY`.
    NotJoinReadOnly,
    /// `PARALLEL_WRITING_NONE_CACHE_READ`.
    NoneCacheRead,
    /// `PARALLEL_WRITING_NOT_JOIN_TOO_BIG_FOR_CACHE`.
    NotJoinTooBigForCache,
}

/// `HttpCache::GetBackendResult`: the net error, and the backend if there is
/// one. The C++ `raw_ptr` is a shared handle here.
pub type GetBackendResult = (Error, Option<BackendHandle>);
/// `HttpCache::GetBackendCallback`.
pub type GetBackendCallback = Box<dyn FnOnce(GetBackendResult)>;

/// A disk cache backend that the cache shares. The backend methods take
/// `&mut self`, so each use borrows it for a short time.
pub type BackendHandle = Rc<RefCell<Box<dyn Backend>>>;

/// A transaction as the cache sees it. `HttpCache::Transaction` is not ported:
/// the transaction type implements this trait with the calls that
/// `http_cache.cc` makes.
///
/// Every method except [`CacheTransaction::cache_io_callback`] must return
/// without calling into the cache. The cache calls `cache_io_callback` after
/// it has released its state, so that callback may call back into the cache.
pub trait CacheTransaction {
    /// Identity of the transaction. Two handles with the same id are the same
    /// transaction. This replaces the C++ pointer comparison.
    fn id(&self) -> u64;
    /// `key()`: the cache key of the transaction.
    fn key(&self) -> Vec<u8>;
    /// `priority()`.
    fn priority(&self) -> RequestPriority;
    /// `method()`.
    fn method(&self) -> String;
    /// `mode()`.
    fn mode(&self) -> TransactionMode;
    /// `partial()`: a range request.
    fn partial(&self) -> bool;
    /// `is_truncated()`.
    fn is_truncated(&self) -> bool;
    /// `GetResponseInfo()`: `None` where C++ returns a null pointer.
    fn response_info(&self) -> Option<Rc<HttpResponseInfo>>;
    /// `cache_io_callback().Run(result)`.
    fn cache_io_callback(&self, result: Error);
    /// `ResetCachePendingState()`.
    fn reset_cache_pending_state(&self);
    /// `CancelEntryLockTimeout()`.
    fn cancel_entry_lock_timeout(&self);
    /// `WriteModeTransactionAboutToBecomeReader()`.
    fn write_mode_transaction_about_to_become_reader(&self);
    /// `SetValidatingCannotProceed()`.
    fn set_validating_cannot_proceed(&self);
}

/// `HttpCache::TransactionList` entries and `TransactionSet` members: shared
/// handles to transactions.
pub type TransactionRef = Rc<dyn CacheTransaction>;

/// `HttpCache::Transaction` as made by the cache. It sets the test hooks that
/// the cache has turned on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransactionTestFlags {
    /// `BypassLockForTest()`.
    pub bypass_lock: bool,
    /// `BypassLockAfterHeadersForTest()`.
    pub bypass_lock_after_headers: bool,
    /// `FailConditionalizationForTest()`.
    pub fail_conditionalization: bool,
}

/// Makes the cache's transactions. `HttpCache::CreateTransaction` returns a
/// `TransactionRef`, because the cache keeps transactions in its queues. The
/// transaction type is not ported, so the caller supplies this factory.
pub trait CacheTransactionFactory {
    /// Makes a transaction for `cache` at `priority`, with the test flags.
    fn create_transaction(
        &self,
        priority: RequestPriority,
        cache: CacheHandle,
        flags: TransactionTestFlags,
    ) -> TransactionRef;
}

/// The part of `HttpNetworkSession` that `HttpCache` calls.
pub trait NetworkSession {
    /// `net_log()`.
    fn net_log(&self) -> Option<Rc<NetLog>>;
    /// `CloseAllConnections(net_error, net_log_reason_utf8)`.
    fn close_all_connections(&mut self, net_error: Error, net_log_reason_utf8: &str);
    /// `CloseIdleConnections(net_log_reason_utf8)`.
    fn close_idle_connections(&mut self, net_log_reason_utf8: &str);
}

/// The part of `HttpTransactionFactory` that `HttpCache` uses for its network
/// layer: the session. The network layer keeps the session of the cache.
pub trait NetworkLayer {
    /// `GetSession()`: `None` where C++ returns a null pointer.
    fn get_session(&mut self) -> Option<&mut dyn NetworkSession>;
}

/// A disk cache backend factory: `HttpCache::BackendFactory`.
pub trait BackendFactory {
    /// `CreateBackend(net_log, callback)`. If the backend is not ready, the
    /// result is `ERR_IO_PENDING` and `callback` is called later.
    fn create_backend(
        &mut self,
        net_log: Option<Rc<NetLog>>,
        callback: BackendResultCallback,
    ) -> BackendResult;

    /// `GetCacheType()`: `None` where C++ returns `std::nullopt`.
    fn get_cache_type(&self) -> Option<CacheType> {
        None
    }

    /// `HasExistingFileToLoad(callback)`.
    fn has_existing_file_to_load(&self, callback: Box<dyn FnOnce(bool)>) {
        callback(false);
    }

    /// `SetMaxBytes(max_bytes)`. The base class does nothing but its `CHECK`.
    ///
    /// # Panics
    ///
    /// Panics if `max_bytes` is negative (`CHECK_GE(max_bytes, 0)`).
    fn set_max_bytes(&mut self, max_bytes: i32) {
        assert!(max_bytes >= 0, "BackendFactory::SetMaxBytes: negative size");
    }
}

/// `HttpCache::WritersDoneWritingToEntry` and the other cache calls made by the
/// writers. Writers are not ported.
#[derive(Clone)]
pub struct WritersInfo {
    /// `TransactionInfo::partial`.
    pub partial: bool,
    /// `TransactionInfo::is_truncated`.
    pub is_truncated: bool,
    /// `TransactionInfo::response_info`.
    pub response_info: Option<Rc<HttpResponseInfo>>,
}

/// `HttpCache::Writers`: the transactions that write to one entry. The writers
/// are made by a [`WritersFactory`].
pub trait Writers {
    /// `CanAddWriters(&pattern)`: returns the answer and the pattern.
    fn can_add_writers(&self) -> (bool, ParallelWritingPattern);
    /// `AddTransaction(transaction, pattern, priority, info)`.
    fn add_transaction(
        &self,
        transaction: TransactionRef,
        pattern: ParallelWritingPattern,
        priority: RequestPriority,
        info: WritersInfo,
    );
    /// `HasTransaction(transaction)`.
    fn has_transaction(&self, transaction: &TransactionRef) -> bool;
    /// `IsEmpty()`.
    fn is_empty(&self) -> bool;
    /// `GetTransactionsCount()`.
    fn get_transactions_count(&self) -> usize;
    /// `RemoveTransaction(transaction, success)`.
    fn remove_transaction(&self, transaction: &TransactionRef, success: bool);
    /// `CanJoin()`.
    fn can_join(&self) -> bool;
    /// `priority()`.
    fn priority(&self) -> RequestPriority;
    /// `GetLoadState()`.
    fn get_load_state(&self) -> LoadState;
}

/// Makes the writers of an entry. `entry` is the `ActiveEntry` the writers
/// belong to, and `cache` is the cache they call back into.
pub trait WritersFactory {
    /// Makes writers for `entry`.
    fn create_writers(&self, cache: CacheHandle, entry: Rc<ActiveEntry>) -> Rc<dyn Writers>;
}

/// The result of `NoVarySearchCache::Lookup`.
#[derive(Clone, Debug)]
pub struct NoVarySearchLookupResult {
    /// `original_url`.
    pub original_url: GURL,
}

/// `net::NoVarySearchCache`. It is not ported.
pub trait NoVarySearchCache {
    /// `Lookup(request_info)`: `None` where C++ returns no result.
    fn lookup(&mut self, request_info: &HttpRequestInfo) -> Option<NoVarySearchLookupResult>;
    /// `ClearData(filter_type, origins, domains, delete_begin, delete_end)`.
    #[allow(clippy::mutable_key_type)]
    fn clear_data(
        &mut self,
        filter_type: UrlFilterType,
        origins: &BTreeSet<Origin>,
        domains: &BTreeSet<String>,
        delete_begin: Time,
        delete_end: Time,
    ) -> bool;
    /// `max_size()`.
    fn max_size(&self) -> usize;
    /// `size()`.
    fn size(&self) -> usize;
    /// `SetMaxSize(max_size)`.
    fn set_max_size(&mut self, max_size: usize);
    /// `MergeFrom(other)`.
    fn merge_from(&mut self, other: &dyn NoVarySearchCache);
}

/// `NoVarySearchCacheStorageFileOperations`: the file operations of the
/// NoVarySearch storage. The header is not ported, so the caller supplies the
/// implementation.
pub trait NoVarySearchCacheStorageFileOperations {}

/// The callback of `NoVarySearchCacheStorage::load`. It gets the loaded cache,
/// or `None` when the load failed.
pub type NoVarySearchLoadCallback = Box<dyn FnOnce(Option<Box<dyn NoVarySearchCache>>)>;

/// `net::NoVarySearchCacheStorage`. It is not ported.
pub trait NoVarySearchCacheStorage {
    /// `Load(file_operations, max_size, callback)`. The callback gets `None`
    /// where the C++ result has no value.
    fn load(
        &mut self,
        file_operations: Box<dyn NoVarySearchCacheStorageFileOperations>,
        max_size: usize,
        callback: NoVarySearchLoadCallback,
    );
    /// `TakeSnapshot()`.
    fn take_snapshot(&mut self);
}

/// Makes the NoVarySearch cache and its storage.
pub trait NoVarySearchCacheFactory {
    /// `std::make_unique<NoVarySearchCache>(max_entries)`.
    fn create_cache(&self, max_entries: usize) -> Box<dyn NoVarySearchCache>;
    /// `NoVarySearchCacheStorage`, which is a member of `HttpCache` in C++.
    fn create_storage(&self) -> Box<dyn NoVarySearchCacheStorage>;
}

/// A task runner of the cache. `GetTaskRunner(priority)->PostTask` in C++.
pub trait TaskRunner {
    /// Posts `task`. `priority` is the priority the task has.
    fn post_task(&self, priority: RequestPriority, task: Box<dyn FnOnce()>);
}

/// `HttpCache::DefaultBackend`: makes the disk cache backend of a path.
pub struct DefaultBackend {
    env: Rc<dyn DiskCacheEnv>,
    cache_type: CacheType,
    backend_type: BackendType,
    file_operations_factory: Option<Rc<dyn BackendFileOperationsFactory>>,
    path: std::path::PathBuf,
    max_bytes: i32,
    hard_reset: bool,
    cache_encryption_delegate: Option<Rc<RefCell<dyn CacheEncryptionDelegate>>>,
    histograms: Histograms,
}

/// The arguments of `DefaultBackend::DefaultBackend`, as one value.
pub struct DefaultBackendParams {
    /// The disk cache environment: the task runner and the file system.
    pub env: Rc<dyn DiskCacheEnv>,
    /// The UMA histograms.
    pub histograms: Histograms,
    /// The kind of cache.
    pub cache_type: CacheType,
    /// The backend implementation.
    pub backend_type: BackendType,
    /// The file operations, if the caller supplies them.
    pub file_operations_factory: Option<Rc<dyn BackendFileOperationsFactory>>,
    /// The directory of the cache.
    pub path: std::path::PathBuf,
    /// The maximum size of the cache in bytes.
    pub max_bytes: i32,
    /// Whether the cache is reset when it is opened.
    pub hard_reset: bool,
    /// The encryption of the entries, if any.
    pub cache_encryption_delegate: Option<Rc<RefCell<dyn CacheEncryptionDelegate>>>,
}

impl DefaultBackend {
    /// `DefaultBackend::DefaultBackend`.
    pub fn new(params: DefaultBackendParams) -> Self {
        let DefaultBackendParams {
            env,
            histograms,
            cache_type,
            backend_type,
            file_operations_factory,
            path,
            max_bytes,
            hard_reset,
            cache_encryption_delegate,
        } = params;
        Self {
            env,
            cache_type,
            backend_type,
            file_operations_factory,
            path,
            max_bytes,
            hard_reset,
            cache_encryption_delegate,
            histograms,
        }
    }

    /// `DefaultBackend::InMemory`: a memory cache with no path.
    pub fn in_memory(
        env: Rc<dyn DiskCacheEnv>,
        histograms: Histograms,
        max_bytes: i32,
    ) -> Box<dyn BackendFactory> {
        Box::new(Self::new(DefaultBackendParams {
            env,
            histograms,
            cache_type: CacheType::MemoryCache,
            backend_type: BackendType::CacheBackendDefault,
            file_operations_factory: None,
            path: std::path::PathBuf::new(),
            max_bytes,
            hard_reset: false,
            cache_encryption_delegate: None,
        }))
    }
}

impl BackendFactory for DefaultBackend {
    /// `DefaultBackend::CreateBackend`. The Android status listener is not
    /// ported.
    fn create_backend(
        &mut self,
        net_log: Option<Rc<NetLog>>,
        callback: BackendResultCallback,
    ) -> BackendResult {
        let reset_handling = if self.hard_reset {
            ResetHandling::Reset
        } else {
            ResetHandling::ResetOnError
        };
        self.histograms
            .record("HttpCache.HardReset", i64::from(self.hard_reset));
        let params = net_http_s4::disk_cache::CacheBackendParams {
            cache_type: self.cache_type,
            backend_type: self.backend_type,
            file_operations: self.file_operations_factory.clone(),
            path: self.path.clone(),
            max_bytes: i64::from(self.max_bytes),
            reset_handling,
            net_log,
            cache_encryption_delegate: self.cache_encryption_delegate.clone(),
        };
        create_cache_backend(self.env.clone(), params, callback)
    }

    /// `DefaultBackend::GetCacheType`.
    fn get_cache_type(&self) -> Option<CacheType> {
        Some(self.cache_type)
    }

    /// `DefaultBackend::HasExistingFileToLoad`. C++ runs this on a thread-pool
    /// task and replies. Here it runs on the calling thread.
    fn has_existing_file_to_load(&self, callback: Box<dyn FnOnce(bool)>) {
        if self.path.as_os_str().is_empty() {
            callback(false);
            return;
        }
        let task_runner = self.env.current_task_runner();
        let mut file_ops: Box<dyn BackendFileOperations> = match &self.file_operations_factory {
            Some(factory) => factory.create(task_runner.clone()),
            None => Box::new(TrivialFileOperations::new(
                self.env.file_system(),
                task_runner,
            )),
        };
        let found = if !file_ops.path_exists(&self.path) {
            false
        } else {
            let mut enumerator = file_ops.enumerate_files(&self.path);
            enumerator.next().is_some()
        };
        callback(found);
    }

    /// `DefaultBackend::SetMaxBytes`.
    ///
    /// # Panics
    ///
    /// Panics if `max_bytes` is negative (`CHECK_GE(max_bytes, 0)`).
    fn set_max_bytes(&mut self, max_bytes: i32) {
        assert!(max_bytes >= 0, "DefaultBackend::SetMaxBytes: negative size");
        self.max_bytes = max_bytes;
    }
}

/// `HttpCache::InvalidationFilter`: a range of last-used times, and the URLs
/// that the filter matches.
#[derive(Clone, Debug)]
pub struct InvalidationFilter {
    /// `begin_time`.
    pub begin_time: Time,
    /// `end_time`.
    pub end_time: Time,
    /// `filter_type`.
    pub filter_type: UrlFilterType,
    /// `origins`.
    pub origins: BTreeSet<Origin>,
    /// `domains`.
    pub domains: BTreeSet<String>,
    /// `was_loaded_from_disk`. Not part of the comparison.
    pub was_loaded_from_disk: bool,
}

impl InvalidationFilter {
    /// `Matches(url, entry)`: the entry was used in the time range, and the URL
    /// matches the filter. `graph` is the suffix list of `DoesUrlMatchFilter`.
    pub fn matches(&self, url: &GURL, entry_last_used: Time, graph: &dyn SuffixSet) -> bool {
        if entry_last_used < self.begin_time || entry_last_used >= self.end_time {
            return false;
        }
        does_url_match_filter(self.filter_type, &self.origins, &self.domains, url, graph)
    }

    /// The `(begin_time, end_time, filter_type, origins, domains)` tuple that
    /// `operator==` and `operator<` compare.
    fn key_tuple(
        &self,
    ) -> (
        Time,
        Time,
        UrlFilterType,
        &BTreeSet<Origin>,
        &BTreeSet<String>,
    ) {
        (
            self.begin_time,
            self.end_time,
            self.filter_type,
            &self.origins,
            &self.domains,
        )
    }
}

impl PartialEq for InvalidationFilter {
    /// `operator==`.
    fn eq(&self, other: &Self) -> bool {
        self.key_tuple() == other.key_tuple()
    }
}

impl Eq for InvalidationFilter {}

impl PartialOrd for InvalidationFilter {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for InvalidationFilter {
    /// `operator<`, as a total order.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key_tuple().cmp(&other.key_tuple())
    }
}

/// The inputs of `HttpCache::GenerateCacheKey`.
#[derive(Clone, Debug)]
pub struct CacheKeyInput<'a> {
    /// `url`.
    pub url: &'a GURL,
    /// `load_flags`.
    pub load_flags: i32,
    /// `network_isolation_key`.
    pub network_isolation_key: &'a NetworkIsolationKey,
    /// `upload_data_identifier`.
    pub upload_data_identifier: Option<i64>,
    /// `is_subframe_document_resource`.
    pub is_subframe_document_resource: bool,
    /// `is_mainframe_navigation`.
    pub is_mainframe_navigation: bool,
    /// `is_shared_resource`.
    pub is_shared_resource: bool,
    /// `initiator`.
    pub initiator: Option<Origin>,
    /// `include_url`.
    pub include_url: bool,
}

/// `HttpUtil::SpecForRequest`: the URL spec after `SimplifyUrlForRequest`.
/// The HTTP util crate does not have it, so it is here.
pub fn spec_for_request(url: &GURL) -> Vec<u8> {
    let deps = Url::default();
    net_base_s1::url_util::simplify_url_for_request(&deps, url)
        .spec()
        .to_vec()
}

/// `HttpCache::IsSplitCacheEnabled`.
pub fn is_split_cache_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SPLIT_CACHE_BY_NETWORK_ISOLATION_KEY)
        || G_ENABLE_SPLIT_CACHE.with(Cell::get)
}

/// `HttpCache::SplitCacheFeatureEnableByDefault`. It has no effect if the
/// feature is overridden, to either state.
///
/// # Panics
///
/// Panics if a cache has already been made or initialized on this thread
/// (`CHECK(!g_enable_split_cache && !g_init_cache)`).
pub fn split_cache_feature_enable_by_default(features: &FeatureList) {
    assert!(
        !G_ENABLE_SPLIT_CACHE.with(Cell::get) && !G_INIT_CACHE.with(Cell::get),
        "SplitCacheFeatureEnableByDefault: a cache was already made"
    );
    if !features.is_overridden(&SPLIT_CACHE_BY_NETWORK_ISOLATION_KEY) {
        G_ENABLE_SPLIT_CACHE.with(|g| g.set(true));
    }
}

/// `HttpCache::ClearGlobalsForTesting`.
pub fn clear_globals_for_testing() {
    G_INIT_CACHE.with(|g| g.set(false));
    G_ENABLE_SPLIT_CACHE.with(|g| g.set(false));
}

/// `HttpCache::GetResourceURLFromHttpCacheKey`: the URL part of a cache key.
pub fn get_resource_url_from_http_cache_key(key: &[u8]) -> &[u8] {
    let Some(pos) = find_bytes(key, b"/", 0) else {
        return &[];
    };
    let Some(pos) = find_bytes(key, b"/", pos + 1) else {
        return &[];
    };
    let mut pos = pos + 1;
    if find_bytes(key, DOUBLE_KEY_PREFIX, pos) == Some(pos) {
        let Some(separator) = rfind_bytes(key, DOUBLE_KEY_SEPARATOR) else {
            return &[];
        };
        pos = separator + DOUBLE_KEY_SEPARATOR.len();
    }
    key.get(pos..).unwrap_or(&[])
}

/// `std::string::find(needle, from)`.
fn find_bytes(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return (from <= haystack.len()).then_some(from);
    }
    if from >= haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|i| i + from)
}

/// `std::string::rfind(needle)`.
fn rfind_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.len() > haystack.len() {
        return None;
    }
    (0..=haystack.len() - needle.len())
        .rev()
        .find(|&i| &haystack[i..i + needle.len()] == needle)
}

/// `HttpCache::GenerateCacheKey`. Returns `None` where C++ returns no key.
pub fn generate_cache_key(
    input: &CacheKeyInput<'_>,
    features: &FeatureList,
    graph: &dyn SuffixSet,
) -> Option<Vec<u8>> {
    let mut isolation_key: Vec<u8> = Vec::new();
    if is_split_cache_enabled(features) {
        if input.network_isolation_key.is_transient() {
            return None;
        }
        if !input.is_shared_resource {
            let subframe_prefix: &[u8] = if input.is_subframe_document_resource {
                SUBFRAME_DOCUMENT_RESOURCE_PREFIX
            } else {
                b""
            };
            let deps = Url::default();
            let is_cross_site_main_frame_navigation = input.is_mainframe_navigation
                && input.initiator.as_ref().is_some_and(|initiator| {
                    !net_base_s1::schemeful_site::SchemefulSite::is_same_site_origins(
                        &deps,
                        graph,
                        initiator,
                        &Origin::create(&deps, input.url),
                    )
                });
            let cross_site_prefix: &[u8] = if is_cross_site_main_frame_navigation {
                CROSS_SITE_MAIN_FRAME_NAVIGATION_PREFIX
            } else {
                b""
            };
            // `*network_isolation_key.ToCacheKeyString()`. The C++ code
            // dereferences the optional, so a missing value gives no key here.
            let nik_string = input.network_isolation_key.to_cache_key_string()?;
            isolation_key.extend_from_slice(DOUBLE_KEY_PREFIX);
            isolation_key.extend_from_slice(subframe_prefix);
            isolation_key.extend_from_slice(cross_site_prefix);
            isolation_key.extend_from_slice(nik_string.as_bytes());
            if input.include_url {
                isolation_key.extend_from_slice(DOUBLE_KEY_SEPARATOR);
            }
        }
    }
    let credential_prefix: &[u8] = if features.is_enabled(&SPLIT_CACHE_BY_INCLUDE_CREDENTIALS)
        && (input.load_flags & LOAD_DO_NOT_SAVE_COOKIES) != 0
    {
        b"0/"
    } else {
        b"1/"
    };
    let mut key = Vec::new();
    key.extend_from_slice(credential_prefix);
    key.extend_from_slice(
        input
            .upload_data_identifier
            .unwrap_or(0)
            .to_string()
            .as_bytes(),
    );
    key.push(b'/');
    key.extend_from_slice(&isolation_key);
    if input.include_url {
        key.extend_from_slice(&spec_for_request(input.url));
    }
    Some(key)
}

/// `HttpCache::GenerateCacheKeyInternal`. `upload_data_identifier` is the
/// identifier of `request.upload_data_stream`, which the
/// `UploadDataStreamInternal` trait does not expose, so the caller passes it.
fn generate_cache_key_internal(
    request: &HttpRequestInfo,
    include_url: bool,
    upload_data_identifier: Option<i64>,
    features: &FeatureList,
    graph: &dyn SuffixSet,
) -> Option<Vec<u8>> {
    let initiator = request.initiator.clone();
    let input = CacheKeyInput {
        url: &request.url,
        load_flags: request.load_flags,
        network_isolation_key: &request.network_isolation_key,
        upload_data_identifier,
        is_subframe_document_resource: request.is_subframe_document_resource,
        is_mainframe_navigation: request.is_main_frame_navigation,
        is_shared_resource: request.is_shared_resource,
        initiator,
        include_url,
    };
    generate_cache_key(&input, features, graph)
}

/// `HttpCache::GenerateCacheKeyForRequest`. See `generate_cache_key_internal`
/// for `upload_data_identifier`.
pub fn generate_cache_key_for_request(
    request: &HttpRequestInfo,
    upload_data_identifier: Option<i64>,
    features: &FeatureList,
    graph: &dyn SuffixSet,
) -> Option<Vec<u8>> {
    generate_cache_key_internal(request, true, upload_data_identifier, features, graph)
}

/// `HttpCache::GenerateCachePartitionKeyForRequest`. See
/// `generate_cache_key_internal` for `upload_data_identifier`.
pub fn generate_cache_partition_key_for_request(
    request: &HttpRequestInfo,
    upload_data_identifier: Option<i64>,
    features: &FeatureList,
    graph: &dyn SuffixSet,
) -> Option<Vec<u8>> {
    generate_cache_key_internal(request, false, upload_data_identifier, features, graph)
}

/// `base::LRUCacheSet`: a set with a size limit. `put` moves the key to the
/// front, `get` does too, and the least recently used key is dropped when the
/// set is over its limit. The `net_http_s3` LRU cache is not public, so the
/// set is here.
#[derive(Debug)]
struct LruSet<K: Ord + Clone> {
    max_size: Option<usize>,
    next_stamp: u64,
    by_key: BTreeMap<K, u64>,
    by_stamp: BTreeMap<u64, K>,
}

impl<K: Ord + Clone> LruSet<K> {
    /// `LRUCacheSet(max_size)`. `None` means no limit.
    fn new(max_size: Option<usize>) -> Self {
        Self {
            max_size,
            next_stamp: 0,
            by_key: BTreeMap::new(),
            by_stamp: BTreeMap::new(),
        }
    }

    /// Takes the next recency stamp.
    fn stamp(&mut self) -> u64 {
        self.next_stamp += 1;
        self.next_stamp
    }

    /// `Put(key)`: inserts or moves the key to the front, then drops the least
    /// recently used keys while the set is over its limit.
    fn put(&mut self, key: K) {
        if let Some(old) = self.by_key.remove(&key) {
            self.by_stamp.remove(&old);
        }
        let stamp = self.stamp();
        self.by_key.insert(key.clone(), stamp);
        self.by_stamp.insert(stamp, key);
        if let Some(max_size) = self.max_size {
            while self.by_key.len() > max_size {
                let Some((_, oldest)) = self.by_stamp.pop_first() else {
                    break;
                };
                self.by_key.remove(&oldest);
            }
        }
    }

    /// `Get(key)`: whether the key is present. A key that is found moves to
    /// the front.
    fn get(&mut self, key: &K) -> bool {
        let Some(old) = self.by_key.get(key).copied() else {
            return false;
        };
        self.by_stamp.remove(&old);
        let stamp = self.stamp();
        self.by_key.insert(key.clone(), stamp);
        self.by_stamp.insert(stamp, key.clone());
        true
    }
}

/// `LogicalInvalidationMatchResult`, the values of
/// `Net.HttpCache.LogicalInvalidation.MatchResult`.
#[derive(Clone, Copy)]
enum LogicalInvalidationMatchResult {
    MatchedStale = 0,
    Unmatched = 1,
}

/// Work for the cache state, run under its borrow.
type Event = Box<dyn FnOnce(&mut CacheState)>;

/// Work that runs after the state is released: transaction callbacks and
/// posted tasks.
pub type Notifications = VecDeque<Box<dyn FnOnce()>>;

/// The shared part of a cache: the state, and the work that arrived while the
/// state was busy.
pub(crate) struct Shared {
    state: RefCell<CacheState>,
    inbox: RefCell<VecDeque<Event>>,
    /// Whether the [`HttpCache`] still exists. It is false from the start of
    /// the destructor, as after `weak_factory_.InvalidateWeakPtrs()`.
    alive: Cell<bool>,
}

/// `base::WeakPtr<HttpCache>`: the way the disk cache, the writers and the
/// transactions reach the cache. Work that arrives while the cache is busy
/// waits in a queue and runs when the cache is free.
#[derive(Clone)]
pub struct CacheHandle {
    shared: Weak<Shared>,
}

impl CacheHandle {
    /// Runs `event` on the cache state. The event runs now, or after the
    /// current operation if the state is busy. Nothing happens if the cache is
    /// gone.
    pub fn run(&self, event: impl FnOnce(&mut CacheState) + 'static) {
        let Some(shared) = self.live() else {
            return;
        };
        shared.inbox.borrow_mut().push_back(Box::new(event));
        pump(&shared);
    }

    /// Whether the cache still exists (`WeakPtr::get() != nullptr`).
    pub fn is_alive(&self) -> bool {
        self.live().is_some()
    }

    /// Calls `f` on the cache state now, then runs the callbacks that it
    /// queued. This is how a transaction calls `cache_->OpenEntry(...)` and the
    /// like. The result is `None` if the cache is gone, or if it is busy: a
    /// disk cache or a transaction must not call back into the cache while the
    /// cache calls it.
    pub fn with<R>(&self, f: impl FnOnce(&mut CacheState) -> R) -> Option<R> {
        let shared = self.live()?;
        let result = {
            let mut state = shared.state.try_borrow_mut().ok()?;
            f(&mut state)
        };
        pump(&shared);
        Some(result)
    }

    /// The shared part, while the cache exists.
    fn live(&self) -> Option<Rc<Shared>> {
        self.shared.upgrade().filter(|shared| shared.alive.get())
    }
}

/// Runs the queued events and the notifications. Each event runs under the
/// state borrow. Each notification runs with no borrow held.
///
/// The notifications of an event run before the next event. What a
/// notification does to the cache, with the notifications that this makes,
/// ends before the next notification starts. So the callbacks come in the
/// order of C++, where each one is a plain call.
fn pump(shared: &Rc<Shared>) {
    loop {
        let batch = {
            let Ok(mut state) = shared.state.try_borrow_mut() else {
                // The outer operation runs the queues when it ends.
                return;
            };
            if !shared.alive.get() {
                state.teardown();
            }
            std::mem::take(&mut state.notifications)
        };
        for notification in batch {
            notification();
        }
        // The borrow of the inbox must end before the event runs.
        let event = shared.inbox.borrow_mut().pop_front();
        let Some(event) = event else {
            return;
        };
        if !shared.alive.get() {
            continue;
        }
        // The state was free at the start of this round, and no notification
        // keeps it.
        event(&mut shared.state.borrow_mut());
    }
}

/// `HttpCache::ActiveEntry`: a disk entry that the cache uses, with its queues
/// of transactions. It is shared with `Rc`. The cache keeps only weak
/// references to it, so it is removed from the cache when its last reference
/// goes, as the C++ destructor does.
pub struct ActiveEntry {
    cache: CacheHandle,
    registry: Rc<RefCell<EntryRegistry>>,
    disk_entry: RefCell<Box<dyn Entry>>,
    inner: RefCell<ActiveEntryInner>,
}

/// The two maps of `HttpCache` that hold entries: `active_entries_` (key to
/// entry) and `doomed_entries_`. The maps keep weak references. The cache and
/// each `ActiveEntry` share the registry, so an entry removes itself from the
/// maps when its last `Rc` is dropped, as the C++ destructor does.
#[derive(Default)]
pub(crate) struct EntryRegistry {
    active: HashMap<Vec<u8>, Weak<ActiveEntry>>,
    doomed: Vec<Weak<ActiveEntry>>,
}

impl EntryRegistry {
    /// Removes every entry. Used when the cache is torn down.
    fn clear(&mut self) {
        self.active.clear();
        self.doomed.clear();
    }
}

/// Whether `weak` refers to the entry at `entry`. The weak pointer keeps the
/// allocation alive, so the address is still valid after the last strong
/// reference has gone.
fn weak_refers_to(weak: &Weak<ActiveEntry>, entry: *const ActiveEntry) -> bool {
    std::ptr::eq(weak.as_ptr(), entry)
}

struct ActiveEntryInner {
    opened: bool,
    add_to_entry_queue: VecDeque<TransactionRef>,
    headers_transaction: Option<TransactionRef>,
    done_headers_queue: VecDeque<TransactionRef>,
    writers: Option<Rc<dyn Writers>>,
    readers: BTreeMap<u64, TransactionRef>,
    will_process_queued_transactions: bool,
    doomed: bool,
}

impl Drop for ActiveEntry {
    /// `~ActiveEntry`. If the cache is alive, the entry leaves the doomed set
    /// (when doomed) or the active map (otherwise) at once. Then the disk entry
    /// is closed.
    ///
    /// # Panics
    ///
    /// Panics if the entry is not where the cache's invariants say it is (the
    /// `CHECK`s of `Deactivate` and `FinalizeDoomed`), unless the thread is
    /// already unwinding. If the registry is busy, the weak reference is left
    /// in place, and the lookups skip it.
    fn drop(&mut self) {
        if self.cache.is_alive() {
            let registry = Rc::clone(&self.registry);
            let borrowed = registry.try_borrow_mut();
            if let Ok(mut registry) = borrowed {
                let consistent = if self.is_doomed() {
                    self.finalize_doomed(&mut registry)
                } else {
                    self.deactivate(&mut registry)
                };
                if !consistent && !std::thread::panicking() {
                    panic!("HttpCache::ActiveEntry: the entry is missing from the cache's maps");
                }
            }
        }
        self.disk_entry.get_mut().close();
    }
}

impl ActiveEntry {
    /// `ActiveEntry::ActiveEntry`. The entry is added to the active map under
    /// its key, as `emplace` does: an entry that is already there is kept.
    /// The caller passes the cache's registry.
    pub(crate) fn new(
        cache: CacheHandle,
        registry: Rc<RefCell<EntryRegistry>>,
        disk_entry: Box<dyn Entry>,
        opened_in: bool,
    ) -> Rc<Self> {
        let entry = Rc::new(Self {
            cache,
            registry,
            disk_entry: RefCell::new(disk_entry),
            inner: RefCell::new(ActiveEntryInner {
                opened: opened_in,
                add_to_entry_queue: VecDeque::new(),
                headers_transaction: None,
                done_headers_queue: VecDeque::new(),
                writers: None,
                readers: BTreeMap::new(),
                will_process_queued_transactions: false,
                doomed: false,
            }),
        });
        let key = entry.key();
        let mut registry = entry.registry.borrow_mut();
        let already_live = registry
            .active
            .get(&key)
            .is_some_and(|weak| weak.strong_count() > 0);
        if !already_live {
            registry.active.insert(key, Rc::downgrade(&entry));
        }
        drop(registry);
        entry
    }

    /// `FinalizeDoomed()`: removes this doomed entry from the doomed set.
    /// Returns false if the entry is not in the set (`CHECK_GT(removed, 0u)`
    /// fails).
    fn finalize_doomed(&self, registry: &mut EntryRegistry) -> bool {
        let me: *const ActiveEntry = self;
        let before = registry.doomed.len();
        registry.doomed.retain(|weak| !weak_refers_to(weak, me));
        registry.doomed.len() != before
    }

    /// `Deactivate()`: removes this entry from the active map, found by its
    /// key. Returns false if the map does not hold this entry under the key
    /// (the `CHECK`s fail). An entry with an empty key goes through
    /// [`Self::slow_deactivate`].
    fn deactivate(&self, registry: &mut EntryRegistry) -> bool {
        let key = self.key();
        if key.is_empty() {
            self.slow_deactivate(registry);
            return true;
        }
        let me: *const ActiveEntry = self;
        match registry.active.get(&key) {
            Some(weak) if weak_refers_to(weak, me) => {
                registry.active.remove(&key);
                true
            }
            _ => false,
        }
    }

    /// `SlowDeactivate()`: the key is not known, so the entry is looked for by
    /// its address. Nothing happens if it is not in the map, as in C++.
    fn slow_deactivate(&self, registry: &mut EntryRegistry) {
        let me: *const ActiveEntry = self;
        let found = registry
            .active
            .iter()
            .find(|(_, weak)| weak_refers_to(weak, me))
            .map(|(key, _)| key.clone());
        if let Some(key) = found {
            registry.active.remove(&key);
        }
    }

    /// The cache this entry belongs to.
    pub fn cache(&self) -> &CacheHandle {
        &self.cache
    }

    /// `GetEntry()`, used for the disk operations. The closure must not call
    /// the entry again.
    pub fn with_disk_entry<R>(&self, f: impl FnOnce(&mut dyn Entry) -> R) -> R {
        let mut entry = self.disk_entry.borrow_mut();
        f(entry.as_mut())
    }

    /// `GetEntry()->GetKey()`.
    pub fn key(&self) -> Vec<u8> {
        self.disk_entry.borrow().get_key()
    }

    /// `opened()`.
    pub fn opened(&self) -> bool {
        self.inner.borrow().opened
    }

    /// `set_opened(opened)`.
    pub fn set_opened(&self, opened: bool) {
        self.inner.borrow_mut().opened = opened;
    }

    /// `will_process_queued_transactions()`.
    pub fn will_process_queued_transactions(&self) -> bool {
        self.inner.borrow().will_process_queued_transactions
    }

    /// `set_will_process_queued_transactions(value)`.
    pub fn set_will_process_queued_transactions(&self, value: bool) {
        self.inner.borrow_mut().will_process_queued_transactions = value;
    }

    /// `add_to_entry_queue().push_back(transaction)`.
    pub fn push_add_to_entry_queue(&self, transaction: TransactionRef) {
        self.inner
            .borrow_mut()
            .add_to_entry_queue
            .push_back(transaction);
    }

    /// `add_to_entry_queue().empty()`.
    pub fn add_to_entry_queue_is_empty(&self) -> bool {
        self.inner.borrow().add_to_entry_queue.is_empty()
    }

    /// `add_to_entry_queue().clear()` after copying it: the queue is returned
    /// and emptied.
    pub fn take_add_to_entry_queue(&self) -> VecDeque<TransactionRef> {
        std::mem::take(&mut self.inner.borrow_mut().add_to_entry_queue)
    }

    /// `done_headers_queue().empty()`.
    pub fn done_headers_queue_is_empty(&self) -> bool {
        self.inner.borrow().done_headers_queue.is_empty()
    }

    /// `done_headers_queue().push_back(transaction)`.
    pub fn push_done_headers_queue(&self, transaction: TransactionRef) {
        self.inner
            .borrow_mut()
            .done_headers_queue
            .push_back(transaction);
    }

    /// `done_headers_queue().front()`.
    pub fn done_headers_front(&self) -> Option<TransactionRef> {
        self.inner.borrow().done_headers_queue.front().cloned()
    }

    /// `done_headers_queue().erase(begin())`.
    pub fn pop_done_headers_front(&self) {
        self.inner.borrow_mut().done_headers_queue.pop_front();
    }

    /// `done_headers_queue().erase(find(transaction))`: whether it was there.
    pub fn remove_done_headers(&self, transaction: &TransactionRef) -> bool {
        let mut inner = self.inner.borrow_mut();
        match inner
            .done_headers_queue
            .iter()
            .position(|t| t.id() == transaction.id())
        {
            Some(index) => {
                inner.done_headers_queue.remove(index);
                true
            }
            None => false,
        }
    }

    /// `headers_transaction()`.
    pub fn headers_transaction(&self) -> Option<TransactionRef> {
        self.inner.borrow().headers_transaction.clone()
    }

    /// `ClearHeadersTransaction()`.
    pub fn clear_headers_transaction(&self) {
        self.inner.borrow_mut().headers_transaction = None;
    }

    /// `HasWriters()`.
    pub fn has_writers(&self) -> bool {
        self.inner.borrow().writers.is_some()
    }

    /// `IsWritingInProgress()`.
    pub fn is_writing_in_progress(&self) -> bool {
        self.has_writers()
    }

    /// `writers()`: `None` where C++ returns null.
    pub fn writers(&self) -> Option<Rc<dyn Writers>> {
        self.inner.borrow().writers.clone()
    }

    /// Sets the writers. `None` is `writers_.reset()`.
    pub fn set_writers(&self, writers: Option<Rc<dyn Writers>>) {
        self.inner.borrow_mut().writers = writers;
    }

    /// `ReleaseWriters()`.
    pub fn release_writers(&self) {
        self.set_writers(None);
    }

    /// `Doom()`: marks the entry and dooms the disk entry.
    pub fn doom(&self) {
        self.inner.borrow_mut().doomed = true;
        self.disk_entry.borrow_mut().doom();
    }

    /// `IsDoomed()`.
    pub fn is_doomed(&self) -> bool {
        self.inner.borrow().doomed
    }

    /// `TransactionInReaders(transaction)`.
    pub fn transaction_in_readers(&self, transaction: &TransactionRef) -> bool {
        self.inner.borrow().readers.contains_key(&transaction.id())
    }

    /// `readers().empty()`.
    pub fn readers_is_empty(&self) -> bool {
        self.inner.borrow().readers.is_empty()
    }

    /// `readers().insert(transaction)`. Returns whether it was new.
    pub fn insert_reader(&self, transaction: TransactionRef) -> bool {
        let mut inner = self.inner.borrow_mut();
        let id = transaction.id();
        if inner.readers.contains_key(&id) {
            return false;
        }
        inner.readers.insert(id, transaction);
        true
    }

    /// `readers().erase(transaction)`. Returns the number removed.
    pub fn remove_reader(&self, transaction: &TransactionRef) -> usize {
        usize::from(
            self.inner
                .borrow_mut()
                .readers
                .remove(&transaction.id())
                .is_some(),
        )
    }

    /// The readers, as a copy.
    pub fn readers(&self) -> Vec<TransactionRef> {
        self.inner.borrow().readers.values().cloned().collect()
    }

    /// `RestartHeadersPhaseTransactions()`. The callbacks with `ERR_CACHE_RACE`
    /// go to `out`.
    pub fn restart_headers_phase_transactions(&self, out: &mut Notifications) {
        if self.headers_transaction().is_some() {
            self.restart_headers_transaction();
        }
        loop {
            let next = self.inner.borrow_mut().done_headers_queue.pop_front();
            let Some(transaction) = next else {
                break;
            };
            out.push_back(Box::new(move || {
                transaction.cache_io_callback(ERR_CACHE_RACE);
            }));
        }
    }

    /// `RestartHeadersTransaction()`.
    pub fn restart_headers_transaction(&self) {
        let headers = self.inner.borrow_mut().headers_transaction.take();
        if let Some(transaction) = headers {
            transaction.set_validating_cannot_proceed();
        }
    }

    /// `ProcessAddToEntryQueue()`. The transaction at the front becomes the
    /// headers transaction, and its callback with `OK` goes to `out`.
    pub fn process_add_to_entry_queue(&self, out: &mut Notifications) {
        if self.inner.borrow().headers_transaction.is_some() {
            return;
        }
        let next = self.inner.borrow_mut().add_to_entry_queue.pop_front();
        let Some(transaction) = next else {
            return;
        };
        self.inner.borrow_mut().headers_transaction = Some(transaction.clone());
        out.push_back(Box::new(move || transaction.cache_io_callback(OK)));
    }

    /// `RemovePendingTransaction(transaction)`.
    pub fn remove_pending_transaction(&self, transaction: &TransactionRef) -> bool {
        let mut inner = self.inner.borrow_mut();
        match inner
            .add_to_entry_queue
            .iter()
            .position(|t| t.id() == transaction.id())
        {
            Some(index) => {
                inner.add_to_entry_queue.remove(index);
                true
            }
            None => false,
        }
    }

    /// `TakeAllQueuedTransactions()`: the done-headers queue, then the
    /// add-to-entry queue. Both queues are empty afterwards.
    pub fn take_all_queued_transactions(&self) -> VecDeque<TransactionRef> {
        let mut inner = self.inner.borrow_mut();
        let mut list = std::mem::take(&mut inner.done_headers_queue);
        list.extend(std::mem::take(&mut inner.add_to_entry_queue));
        list
    }

    /// `CanTransactionWriteResponseHeaders(transaction, is_partial)`.
    ///
    /// # Panics
    ///
    /// Panics if `transaction` is the current writer and it is not partial
    /// (`CHECK(is_partial)`).
    pub fn can_transaction_write_response_headers(
        &self,
        transaction: &TransactionRef,
        is_partial: bool,
    ) -> bool {
        let inner = self.inner.borrow();
        if let Some(writers) = &inner.writers {
            if writers.has_transaction(transaction) {
                assert!(
                    is_partial,
                    "CanTransactionWriteResponseHeaders: not partial"
                );
                return true;
            }
        }
        let is_headers = inner
            .headers_transaction
            .as_ref()
            .is_some_and(|t| t.id() == transaction.id());
        if !is_headers {
            return false;
        }
        if !transaction.mode().has_write() {
            return false;
        }
        let writers_empty = inner.writers.as_ref().is_none_or(|w| w.is_empty());
        writers_empty && inner.done_headers_queue.is_empty() && inner.readers.is_empty()
    }

    /// The highest priority of the transactions in the queues, the headers
    /// transaction and the writers. It is `IDLE` at least.
    pub fn highest_priority(&self) -> RequestPriority {
        let inner = self.inner.borrow();
        let mut highest = RequestPriority::Idle;
        for transaction in inner.done_headers_queue.iter() {
            highest = highest.max(transaction.priority());
        }
        for transaction in inner.add_to_entry_queue.iter() {
            highest = highest.max(transaction.priority());
        }
        for transaction in inner.readers.values() {
            highest = highest.max(transaction.priority());
        }
        if let Some(transaction) = &inner.headers_transaction {
            highest = highest.max(transaction.priority());
        }
        if let Some(writers) = &inner.writers {
            highest = highest.max(writers.priority());
        }
        highest
    }
}

/// `HttpCache::PendingOp`: the work in progress for one key. Work for the same
/// key waits in `pending_queue`.
struct PendingOp {
    /// The key of the entry, or the empty key for the backend.
    key: Vec<u8>,
    /// `entry`: the disk entry, once it is open or created.
    entry: Option<Box<dyn Entry>>,
    /// `entry_opened`: rather than created.
    entry_opened: bool,
    /// `backend`: the backend, once it is created.
    backend: Option<Box<dyn Backend>>,
    /// `writer`: the operation in progress.
    writer: Option<WorkItem>,
    /// `callback_will_delete`.
    callback_will_delete: bool,
    /// `pending_queue`.
    pending_queue: VecDeque<WorkItem>,
}

/// `HttpCache::WorkItemOperation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorkItemOperation {
    CreateBackend,
    OpenOrCreateEntry,
    OpenEntry,
    CreateEntry,
    DoomEntry,
}

/// The slot that a work item fills with the active entry. It is the
/// `scoped_refptr<ActiveEntry>*` of C++.
pub type EntrySlot = Rc<RefCell<Option<Rc<ActiveEntry>>>>;

/// The items that still wait after `OnIOComplete` has handled the first one,
/// with the local variables of its loop.
struct WaitingItems {
    items: VecDeque<WorkItem>,
    /// The operation that ended, `op`.
    operation: WorkItemOperation,
    result: Error,
    key: Vec<u8>,
    entry: Option<Rc<ActiveEntry>>,
    try_restart_requests: bool,
}

/// `HttpCache::WorkItem`.
struct WorkItem {
    operation: WorkItemOperation,
    transaction: Option<TransactionRef>,
    entry: Option<EntrySlot>,
    callback: Option<CompletionOnceCallback>,
}

impl WorkItem {
    /// The constructor for a transaction that waits for an entry.
    fn for_transaction(
        operation: WorkItemOperation,
        transaction: Option<TransactionRef>,
        entry: Option<EntrySlot>,
    ) -> Self {
        Self {
            operation,
            transaction,
            entry,
            callback: None,
        }
    }

    /// The constructor for a callback.
    fn for_callback(
        operation: WorkItemOperation,
        transaction: Option<TransactionRef>,
        callback: Option<CompletionOnceCallback>,
    ) -> Self {
        Self {
            operation,
            transaction,
            entry: None,
            callback,
        }
    }

    /// `NotifyTransaction(result, entry)`: sets the entry slot now, and queues
    /// the transaction's callback.
    fn notify_transaction(
        &self,
        result: Error,
        entry: Option<Rc<ActiveEntry>>,
        out: &mut Notifications,
    ) {
        if let Some(slot) = &self.entry {
            *slot.borrow_mut() = entry;
        }
        if let Some(transaction) = &self.transaction {
            let transaction = transaction.clone();
            out.push_back(Box::new(move || transaction.cache_io_callback(result)));
        }
    }

    /// `DoCallback(result)`: queues the user callback. Returns whether there
    /// was one.
    fn do_callback(&mut self, result: Error, out: &mut Notifications) -> bool {
        match self.callback.take() {
            Some(callback) => {
                out.push_back(Box::new(move || callback(result)));
                true
            }
            None => false,
        }
    }

    /// `ClearTransaction()`.
    fn clear_transaction(&mut self) {
        self.transaction = None;
    }

    /// `ClearEntry()`.
    fn clear_entry(&mut self) {
        self.entry = None;
    }

    /// `ClearCallback()`.
    fn clear_callback(&mut self) {
        self.callback = None;
    }

    /// `Matches(transaction)`.
    fn matches(&self, transaction: &TransactionRef) -> bool {
        self.transaction
            .as_ref()
            .is_some_and(|t| t.id() == transaction.id())
    }

    /// `IsValid()`.
    fn is_valid(&self) -> bool {
        self.transaction.is_some() || self.entry.is_some() || self.callback.is_some()
    }
}

/// The objects that `HttpCache` is made with. C++ takes the network layer, the
/// backend factory and the file operations in its constructor, and the rest
/// are globals, members or the thread's task runner.
pub struct HttpCacheDeps {
    /// The network layer, `network_layer`.
    pub network_layer: Box<dyn NetworkLayer>,
    /// The backend factory, `backend_factory`. It may be `None`, as in C++.
    pub backend_factory: Option<Box<dyn BackendFactory>>,
    /// `file_operations`, for the NoVarySearch storage.
    pub file_operations: Option<Box<dyn NoVarySearchCacheStorageFileOperations>>,
    /// Makes the transactions.
    pub transaction_factory: Rc<dyn CacheTransactionFactory>,
    /// Makes the writers of an entry.
    pub writers_factory: Rc<dyn WritersFactory>,
    /// Makes the NoVarySearch cache and its storage.
    pub no_vary_search_factory: Rc<dyn NoVarySearchCacheFactory>,
    /// `base::SingleThreadTaskRunner::GetCurrentDefault()`.
    pub task_runner: Rc<dyn TaskRunner>,
    /// The `net::GetTaskRunner(priority)` runner, used when
    /// `NetTaskSchedulerHttpCache` is on.
    pub scheduler_task_runner: Rc<dyn TaskRunner>,
    /// SHA-256, for the keys that are marked no-store.
    pub sha256: Rc<dyn Sha256>,
    /// The public suffix list, for the registry-controlled domains.
    pub registry: Rc<dyn SuffixSet>,
    /// `clock_`: the default clock is the system clock.
    pub clock: Rc<dyn Clock>,
    /// The UMA histograms.
    pub histograms: Histograms,
    /// The feature states. In C++ this is the process-wide `FeatureList`.
    pub features: FeatureList,
}

/// Everything that `HttpCache` keeps: its members in C++. It is only reached
/// through [`CacheHandle`] or the `HttpCache` methods, so the borrow is short.
pub struct CacheState {
    self_handle: CacheHandle,
    net_log: Option<Rc<NetLog>>,
    backend_factory: Option<Box<dyn BackendFactory>>,
    building_backend: bool,
    bypass_lock_for_test: bool,
    bypass_lock_after_headers_for_test: bool,
    delay_add_transaction_to_entry_for_test: bool,
    fail_conditionalization_for_test: bool,
    mode: Mode,
    network_layer: Box<dyn NetworkLayer>,
    disk_cache: Option<BackendHandle>,
    entries: Rc<RefCell<EntryRegistry>>,
    invalidation_filters: Vec<InvalidationFilter>,
    pending_ops: HashMap<Vec<u8>, Rc<RefCell<PendingOp>>>,
    clock: Rc<dyn Clock>,
    compression_max_size_for_testing: Option<i64>,
    keys_marked_no_store: LruSet<[u8; 32]>,
    no_vary_search_cache: Option<Box<dyn NoVarySearchCache>>,
    no_vary_search_cache_storage: Box<dyn NoVarySearchCacheStorage>,
    file_operations: Option<Box<dyn NoVarySearchCacheStorageFileOperations>>,
    transaction_factory: Rc<dyn CacheTransactionFactory>,
    writers_factory: Rc<dyn WritersFactory>,
    task_runner: Rc<dyn TaskRunner>,
    scheduler_task_runner: Rc<dyn TaskRunner>,
    sha256: Rc<dyn Sha256>,
    registry: Rc<dyn SuffixSet>,
    histograms: Histograms,
    features: FeatureList,
    notifications: Notifications,
}

/// Converts a part of a cache key to a `GURL`. A key from a damaged disk entry
/// may not be UTF-8. Such bytes become U+FFFD, as in the C++ URL parser, so a
/// damaged entry can still match an invalidation filter.
fn gurl_from_bytes(bytes: &[u8]) -> GURL {
    url_parse_s1::gurl(&String::from_utf8_lossy(bytes))
}

/// The entry operations that `OpenOrCreateEntry`, `OpenEntry` and `CreateEntry`
/// share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryOperation {
    OpenOrCreate,
    Open,
    Create,
}

impl CacheState {
    /// The `HttpCache` constructor, for the state.
    fn new(self_handle: CacheHandle, deps: HttpCacheDeps, net_log: Option<Rc<NetLog>>) -> Self {
        let HttpCacheDeps {
            network_layer,
            backend_factory,
            file_operations,
            transaction_factory,
            writers_factory,
            no_vary_search_factory,
            task_runner,
            scheduler_task_runner,
            sha256,
            registry,
            clock,
            histograms,
            features,
        } = deps;
        let max_no_store = AVOID_ENTRY_CREATION_FOR_NO_STORE_CACHE_SIZE.get(&features);
        let mut no_vary_search_cache = None;
        if features.is_enabled(&HTTP_CACHE_NO_VARY_SEARCH) {
            let max_entries = HTTP_CACHE_NO_VARY_SEARCH_CACHE_MAX_ENTRIES.get(&features);
            if max_entries != 0 {
                no_vary_search_cache = Some(no_vary_search_factory.create_cache(max_entries));
            }
        }
        Self {
            self_handle,
            net_log,
            backend_factory,
            building_backend: false,
            bypass_lock_for_test: false,
            bypass_lock_after_headers_for_test: false,
            delay_add_transaction_to_entry_for_test: false,
            fail_conditionalization_for_test: false,
            mode: Mode::Normal,
            network_layer,
            disk_cache: None,
            entries: Rc::new(RefCell::new(EntryRegistry::default())),
            invalidation_filters: Vec::new(),
            pending_ops: HashMap::new(),
            clock,
            compression_max_size_for_testing: None,
            // C++ converts a negative size to a very large `size_t`: no limit.
            keys_marked_no_store: LruSet::new(usize::try_from(max_no_store).ok()),
            no_vary_search_cache,
            no_vary_search_cache_storage: no_vary_search_factory.create_storage(),
            file_operations,
            transaction_factory,
            writers_factory,
            task_runner,
            scheduler_task_runner,
            sha256,
            registry,
            histograms,
            features,
            notifications: VecDeque::new(),
        }
    }

    /// The part of the constructor that starts the disk cache early.
    fn initialize_backend_early(&mut self) {
        if !self
            .features
            .is_enabled(&HTTP_CACHE_INITIALIZE_DISK_CACHE_BACKEND_EARLY)
        {
            return;
        }
        let Some(factory) = self.backend_factory.as_ref() else {
            return;
        };
        let Some(cache_type) = factory.get_cache_type() else {
            return;
        };
        if cache_type != CacheType::DiskCache {
            return;
        }
        if !HTTP_CACHE_INITIALIZE_DISK_CACHE_BACKEND_EARLY_CHECK_DISK.get(&self.features) {
            self.create_backend(None);
            self.histograms.record("HttpCache.CreateBackendEarly", 1);
        } else {
            let handle = self.self_handle.clone();
            let histograms = self.histograms.clone();
            factory.has_existing_file_to_load(Box::new(move |has_file| {
                if !handle.is_alive() {
                    histograms.record("HttpCache.CreateBackendEarly", 0);
                    return;
                }
                handle.run(move |st| {
                    let mut create_backend = false;
                    if has_file {
                        if st.disk_cache.is_none() {
                            st.create_backend(None);
                        }
                        create_backend = true;
                    }
                    st.histograms
                        .record("HttpCache.CreateBackendEarly", i64::from(create_backend));
                });
            }));
        }
    }

    /// The `HttpCache` destructor: drops the entries, the backend and the
    /// pending operations. Callbacks that come later find the cache gone.
    fn teardown(&mut self) {
        self.entries.borrow_mut().clear();
        self.disk_cache = None;
        for op in self.pending_ops.values() {
            let mut op = op.borrow_mut();
            op.writer = None;
            op.pending_queue.clear();
        }
    }

    /// `GetTaskRunner(priority)`.
    pub fn get_task_runner(&self, priority: RequestPriority) -> Rc<dyn TaskRunner> {
        let _ = priority;
        if self.features.is_enabled(&NET_TASK_SCHEDULER_HTTP_CACHE) {
            self.scheduler_task_runner.clone()
        } else {
            self.task_runner.clone()
        }
    }

    /// Posts `task` on the runner of `priority`. The post waits for the
    /// notifications, so that it never runs under the state borrow.
    fn post(&mut self, priority: RequestPriority, task: Box<dyn FnOnce()>) {
        let runner = self.get_task_runner(priority);
        self.notifications
            .push_back(Box::new(move || runner.post_task(priority, task)));
    }

    /// `HttpCache::GetActiveEntry`'s lookup, without the invalidation check. It
    /// removes a dead weak entry, which the C++ destructor would have removed.
    pub fn live_active_entry(&mut self, key: &[u8]) -> Option<Rc<ActiveEntry>> {
        let mut registry = self.entries.borrow_mut();
        match registry.active.get(key).and_then(Weak::upgrade) {
            Some(entry) => Some(entry),
            None => {
                registry.active.remove(key);
                None
            }
        }
    }

    /// `HasActiveEntry(key)`.
    pub fn has_active_entry(&mut self, key: &[u8]) -> bool {
        self.live_active_entry(key).is_some()
    }

    /// `GetActiveEntry(key)`.
    pub fn get_active_entry(&mut self, key: &[u8]) -> Option<Rc<ActiveEntry>> {
        let entry = self.live_active_entry(key)?;
        if entry.opened() && entry.with_disk_entry(|disk| self.is_invalidated(disk)) {
            self.doom_entry(key, None);
            return None;
        }
        Some(entry)
    }

    /// `ActivateEntry(disk_entry, opened)`. An invalidated opened entry is
    /// doomed, and it is returned so the caller can close it.
    pub fn activate_entry(
        &mut self,
        mut disk_entry: Box<dyn Entry>,
        opened: bool,
    ) -> Result<Rc<ActiveEntry>, Box<dyn Entry>> {
        if opened && self.is_invalidated(disk_entry.as_mut()) {
            disk_entry.doom();
            return Err(disk_entry);
        }
        // The constructor adds the entry to the active map.
        Ok(ActiveEntry::new(
            self.self_handle.clone(),
            Rc::clone(&self.entries),
            disk_entry,
            opened,
        ))
    }

    /// `GetPendingOp(key)`.
    fn get_pending_op(&mut self, key: &[u8]) -> Rc<RefCell<PendingOp>> {
        self.pending_ops
            .entry(key.to_vec())
            .or_insert_with(|| {
                Rc::new(RefCell::new(PendingOp {
                    key: key.to_vec(),
                    entry: None,
                    entry_opened: false,
                    backend: None,
                    writer: None,
                    callback_will_delete: false,
                    pending_queue: VecDeque::new(),
                }))
            })
            .clone()
    }

    /// `DeletePendingOp(pending_op)`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not empty and the pending op is not in the map
    /// (`CHECK_GT(removed, 0u)`).
    fn delete_pending_op(&mut self, pending_op: &Rc<RefCell<PendingOp>>) {
        let key = pending_op.borrow().key.clone();
        if !key.is_empty() {
            assert!(
                self.pending_ops.remove(&key).is_some(),
                "DeletePendingOp: the pending op is not in the map"
            );
        } else {
            let found = self
                .pending_ops
                .iter()
                .find(|(_, op)| Rc::ptr_eq(op, pending_op))
                .map(|(key, _)| key.clone());
            if let Some(key) = found {
                self.pending_ops.remove(&key);
            }
        }
    }

    /// `CreateAndSetWorkItem`. If there is a writer, the item waits in the
    /// queue and the result is `ERR_IO_PENDING`.
    fn create_and_set_work_item(
        &mut self,
        entry: Option<EntrySlot>,
        transaction: Option<TransactionRef>,
        operation: WorkItemOperation,
        pending_op: &Rc<RefCell<PendingOp>>,
    ) -> Error {
        let item = WorkItem::for_transaction(operation, transaction, entry);
        let mut op = pending_op.borrow_mut();
        if op.writer.is_some() {
            op.pending_queue.push_back(item);
            return ERR_IO_PENDING;
        }
        op.writer = Some(item);
        OK
    }

    /// The callback that the disk cache calls for a pending operation.
    fn pending_op_callback(&self, pending_op: &Rc<RefCell<PendingOp>>) -> CompletionOnceCallback {
        let handle = self.self_handle.clone();
        let op = pending_op.clone();
        Box::new(move |result| {
            handle.run(move |st| {
                op.borrow_mut().callback_will_delete = false;
                st.on_io_complete(result, &op);
            });
        })
    }

    /// The callback that the disk cache calls with an entry.
    fn entry_callback(&self, pending_op: &Rc<RefCell<PendingOp>>) -> Box<dyn FnOnce(EntryResult)> {
        let handle = self.self_handle.clone();
        let op = pending_op.clone();
        Box::new(move |result| {
            handle.run(move |st| st.on_pending_creation_op_complete(result, &op));
        })
    }

    /// The callback that the disk cache calls with a backend.
    fn backend_callback(
        &self,
        pending_op: &Rc<RefCell<PendingOp>>,
    ) -> Box<dyn FnOnce(BackendResult)> {
        let handle = self.self_handle.clone();
        let op = pending_op.clone();
        Box::new(move |result| {
            handle.run(move |st| st.on_pending_backend_creation_op_complete(result, &op));
        })
    }

    /// `OnPendingCreationOpComplete`.
    fn on_pending_creation_op_complete(
        &mut self,
        mut result: EntryResult,
        pending_op: &Rc<RefCell<PendingOp>>,
    ) {
        let rv = result.net_error();
        {
            let mut op = pending_op.borrow_mut();
            op.entry_opened = result.opened();
            op.entry = result.release_entry();
            op.callback_will_delete = false;
        }
        self.on_io_complete(rv, pending_op);
    }

    /// `OnPendingBackendCreationOpComplete`.
    fn on_pending_backend_creation_op_complete(
        &mut self,
        result: BackendResult,
        pending_op: &Rc<RefCell<PendingOp>>,
    ) {
        let rv = result.net_error;
        {
            let mut op = pending_op.borrow_mut();
            op.backend = result.backend;
            op.callback_will_delete = false;
        }
        self.on_io_complete(rv, pending_op);
    }

    /// `CreateBackend(callback)`. The callback may be `None`.
    pub fn create_backend(&mut self, callback: Option<CompletionOnceCallback>) -> Error {
        if self.backend_factory.is_none() {
            return ERR_FAILED;
        }
        let callback_is_null = callback.is_none();
        let item = WorkItem::for_callback(WorkItemOperation::CreateBackend, None, callback);
        let pending_op = self.get_pending_op(&[]);
        if self.building_backend {
            if !callback_is_null {
                pending_op.borrow_mut().pending_queue.push_back(item);
            }
            return ERR_IO_PENDING;
        }
        let net_log = self.net_log.clone();
        let backend_callback = self.backend_callback(&pending_op);
        let Some(factory) = self.backend_factory.as_mut() else {
            return ERR_FAILED;
        };
        self.building_backend = true;
        pending_op.borrow_mut().writer = Some(item);
        let result = factory.create_backend(net_log, backend_callback);
        if result.net_error == ERR_IO_PENDING {
            pending_op.borrow_mut().callback_will_delete = true;
            return ERR_IO_PENDING;
        }
        if let Some(writer) = pending_op.borrow_mut().writer.as_mut() {
            writer.clear_callback();
        }
        let rv = result.net_error;
        self.on_pending_backend_creation_op_complete(result, &pending_op);
        rv
    }

    /// `GetBackendForTransaction`: a transaction waits for the backend that is
    /// being made.
    pub fn get_backend_for_transaction(&mut self, transaction: TransactionRef) -> Error {
        if self.disk_cache.is_some() {
            return OK;
        }
        if !self.building_backend {
            return ERR_FAILED;
        }
        let item =
            WorkItem::for_callback(WorkItemOperation::CreateBackend, Some(transaction), None);
        let pending_op = self.get_pending_op(&[]);
        pending_op.borrow_mut().pending_queue.push_back(item);
        ERR_IO_PENDING
    }

    /// `ReportGetBackendResult`. The callback is queued.
    fn report_get_backend_result(&mut self, callback: GetBackendCallback, net_error: Error) {
        let disk_cache = self.disk_cache.clone();
        self.notifications
            .push_back(Box::new(move || callback((net_error, disk_cache))));
    }

    /// `GetBackend(callback)`.
    pub fn get_backend(&mut self, callback: GetBackendCallback) -> GetBackendResult {
        if let Some(disk_cache) = self.disk_cache.clone() {
            return (OK, Some(disk_cache));
        }
        if self.backend_factory.is_none() {
            return (ERR_FAILED, None);
        }
        let handle = self.self_handle.clone();
        let report: CompletionOnceCallback = Box::new(move |net_error| {
            handle.run(move |st| st.report_get_backend_result(callback, net_error));
        });
        let rv = self.create_backend(Some(report));
        (rv, self.disk_cache.clone())
    }

    /// `GetCurrentBackend()`.
    pub fn get_current_backend(&self) -> Option<BackendHandle> {
        self.disk_cache.clone()
    }

    /// `DoomActiveEntry(key)`.
    pub fn doom_active_entry(&mut self, key: &[u8]) {
        if self.live_active_entry(key).is_none() {
            return;
        }
        self.doom_entry(key, None);
    }

    /// `DoomEntry(key, transaction)`. An active entry is doomed and moved to
    /// the doomed set. Otherwise the doom waits for the disk cache.
    pub fn doom_entry(&mut self, key: &[u8], transaction: Option<TransactionRef>) -> Error {
        if let Some(entry) = self.live_active_entry(key) {
            {
                let mut registry = self.entries.borrow_mut();
                registry.active.remove(key);
                registry.doomed.push(Rc::downgrade(&entry));
            }
            entry.doom();
            return OK;
        }
        self.async_doom_entry(key, transaction)
    }

    /// `AsyncDoomEntry(key, transaction)`.
    pub fn async_doom_entry(&mut self, key: &[u8], transaction: Option<TransactionRef>) -> Error {
        let Some(backend) = self.disk_cache.clone() else {
            return ERR_FAILED;
        };
        let pending_op = self.get_pending_op(key);
        let rv = self.create_and_set_work_item(
            None,
            transaction.clone(),
            WorkItemOperation::DoomEntry,
            &pending_op,
        );
        if rv != OK {
            return rv;
        }
        let priority = transaction
            .as_ref()
            .map_or(RequestPriority::Lowest, |t| t.priority());
        let callback = self.pending_op_callback(&pending_op);
        let rv = backend.borrow_mut().doom_entry(key, priority, callback);
        if rv == ERR_IO_PENDING {
            pending_op.borrow_mut().callback_will_delete = true;
            return rv;
        }
        if let Some(writer) = pending_op.borrow_mut().writer.as_mut() {
            writer.clear_transaction();
        }
        pending_op.borrow_mut().callback_will_delete = false;
        self.on_io_complete(rv, &pending_op);
        rv
    }

    /// `DoomMainEntryForUrl`.
    pub fn doom_main_entry_for_url(
        &mut self,
        url: &GURL,
        isolation_key: &NetworkIsolationKey,
        is_subframe_document_resource: bool,
        is_main_frame_navigation: bool,
        initiator: Option<Origin>,
    ) {
        if self.disk_cache.is_none() {
            return;
        }
        let temp_info = HttpRequestInfo {
            url: url.clone(),
            method: "GET".to_owned(),
            network_isolation_key: isolation_key.clone(),
            network_anonymization_key: NetworkAnonymizationKey::create_from_network_isolation_key(
                isolation_key,
            ),
            is_subframe_document_resource,
            is_main_frame_navigation,
            initiator,
            ..HttpRequestInfo::default()
        };
        let Some(key) =
            generate_cache_key_for_request(&temp_info, None, &self.features, &*self.registry)
        else {
            return;
        };
        if self.live_active_entry(&key).is_some() {
            self.doom_entry(&key, None);
        } else {
            self.async_doom_entry(&key, None);
        }
    }

    /// `OpenOrCreateEntry`, `OpenEntry` and `CreateEntry`.
    fn entry_operation(
        &mut self,
        operation: EntryOperation,
        key: &[u8],
        entry: EntrySlot,
        transaction: TransactionRef,
    ) -> Error {
        if operation == EntryOperation::Create && self.has_active_entry(key) {
            return ERR_CACHE_RACE;
        }
        let Some(backend) = self.disk_cache.clone() else {
            return ERR_FAILED;
        };
        let work_operation = match operation {
            EntryOperation::OpenOrCreate => WorkItemOperation::OpenOrCreateEntry,
            EntryOperation::Open => WorkItemOperation::OpenEntry,
            EntryOperation::Create => WorkItemOperation::CreateEntry,
        };
        let pending_op = self.get_pending_op(key);
        let rv = self.create_and_set_work_item(
            Some(entry),
            Some(transaction.clone()),
            work_operation,
            &pending_op,
        );
        if rv != OK {
            return rv;
        }
        let priority = transaction.priority();
        let callback = self.entry_callback(&pending_op);
        let entry_result = {
            let mut backend = backend.borrow_mut();
            match operation {
                EntryOperation::OpenOrCreate => {
                    backend.open_or_create_entry(key, priority, callback)
                }
                EntryOperation::Open => backend.open_entry(key, priority, callback),
                EntryOperation::Create => backend.create_entry(key, priority, callback),
            }
        };
        let rv = entry_result.net_error();
        if rv == ERR_IO_PENDING {
            pending_op.borrow_mut().callback_will_delete = true;
            return ERR_IO_PENDING;
        }
        if let Some(writer) = pending_op.borrow_mut().writer.as_mut() {
            writer.clear_transaction();
        }
        self.on_pending_creation_op_complete(entry_result, &pending_op);
        rv
    }

    /// `OpenOrCreateEntry(key, entry, transaction)`.
    pub fn open_or_create_entry(
        &mut self,
        key: &[u8],
        entry: EntrySlot,
        transaction: TransactionRef,
    ) -> Error {
        self.entry_operation(EntryOperation::OpenOrCreate, key, entry, transaction)
    }

    /// `OpenEntry(key, entry, transaction)`.
    pub fn open_entry(
        &mut self,
        key: &[u8],
        entry: EntrySlot,
        transaction: TransactionRef,
    ) -> Error {
        self.entry_operation(EntryOperation::Open, key, entry, transaction)
    }

    /// `CreateEntry(key, entry, transaction)`.
    pub fn create_entry(
        &mut self,
        key: &[u8],
        entry: EntrySlot,
        transaction: TransactionRef,
    ) -> Error {
        self.entry_operation(EntryOperation::Create, key, entry, transaction)
    }

    /// `AddTransactionToEntry(entry, transaction)`.
    pub fn add_transaction_to_entry(
        &mut self,
        entry: Rc<ActiveEntry>,
        transaction: TransactionRef,
    ) -> Error {
        entry.push_add_to_entry_queue(transaction);
        if !self.bypass_lock_for_test {
            self.process_queued_transactions(&entry);
        }
        ERR_IO_PENDING
    }

    /// `DoneWithResponseHeaders(entry, transaction, is_partial)`.
    pub fn done_with_response_headers(
        &mut self,
        entry: &Rc<ActiveEntry>,
        transaction: &TransactionRef,
        is_partial: bool,
    ) -> Error {
        let _ = is_partial;
        if let Some(writers) = entry.writers() {
            if writers.has_transaction(transaction) {
                return OK;
            }
        }
        entry.clear_headers_transaction();
        if transaction.mode().has_write() && !entry.has_writers() && entry.readers_is_empty() {
            let pattern = self.can_transaction_join_existing_writers(transaction);
            self.add_transaction_to_writers(entry, transaction.clone(), pattern);
            self.process_queued_transactions(entry);
            return OK;
        }
        entry.push_done_headers_queue(transaction.clone());
        self.process_queued_transactions(entry);
        ERR_IO_PENDING
    }

    /// `DoneWithEntry(entry, transaction, entry_is_complete, is_partial)`.
    pub fn done_with_entry(
        &mut self,
        entry: &Rc<ActiveEntry>,
        transaction: &TransactionRef,
        entry_is_complete: bool,
        is_partial: bool,
    ) {
        let is_mode_read_only = transaction.mode() == TransactionMode::READ;
        if !entry_is_complete && !is_mode_read_only && is_partial {
            entry.with_disk_entry(|disk| disk.cancel_sparse_io());
        }
        if entry.remove_done_headers(transaction) {
            if !entry_is_complete && !is_mode_read_only {
                self.process_entry_failure(entry.clone());
            }
            return;
        }
        let is_headers = entry
            .headers_transaction()
            .is_some_and(|h| h.id() == transaction.id());
        if is_headers {
            entry.clear_headers_transaction();
            if entry_is_complete || is_mode_read_only {
                self.process_queued_transactions(entry);
            } else {
                self.process_entry_failure(entry.clone());
            }
            return;
        }
        if let Some(writers) = entry.writers() {
            if writers.has_transaction(transaction) {
                writers.remove_transaction(transaction, entry_is_complete);
                return;
            }
        }
        // `CHECK_GT(removed, 0u)`: the transaction must be a reader.
        let removed = entry.remove_reader(transaction);
        assert!(
            removed > 0,
            "DoneWithEntry: the transaction is not a reader"
        );
        self.process_queued_transactions(entry);
    }

    /// `WritersDoomEntryRestartTransactions`, called by the writers.
    pub fn writers_doom_entry_restart_transactions(&mut self, entry: Rc<ActiveEntry>) {
        self.process_entry_failure(entry);
    }

    /// `WritersDoneWritingToEntry`, called by the writers.
    pub fn writers_done_writing_to_entry(
        &mut self,
        entry: Rc<ActiveEntry>,
        success: bool,
        should_keep_entry: bool,
        make_readers: Vec<TransactionRef>,
    ) {
        if !success && should_keep_entry {
            entry.restart_headers_phase_transactions(&mut self.notifications);
            entry.release_writers();
            self.process_queued_transactions(&entry);
            return;
        }
        if success {
            for reader in make_readers {
                reader.write_mode_transaction_about_to_become_reader();
                entry.insert_reader(reader);
            }
            entry.release_writers();
            self.process_queued_transactions(&entry);
        } else {
            entry.release_writers();
            self.process_entry_failure(entry);
        }
    }

    /// `DoomEntryValidationNoMatch(entry)`.
    pub fn doom_entry_validation_no_match(&mut self, entry: Rc<ActiveEntry>) {
        entry.clear_headers_transaction();
        let key = entry.key();
        self.doom_active_entry(&key);
        let queued = entry.take_add_to_entry_queue();
        for transaction in queued {
            transaction.reset_cache_pending_state();
            transaction.cancel_entry_lock_timeout();
            let priority = transaction.priority();
            self.post(
                priority,
                Box::new(move || transaction.cache_io_callback(ERR_CACHE_RACE)),
            );
        }
    }

    /// `ProcessEntryFailure(entry)`.
    pub fn process_entry_failure(&mut self, entry: Rc<ActiveEntry>) {
        if entry.headers_transaction().is_some() {
            entry.restart_headers_transaction();
        }
        let list = entry.take_all_queued_transactions();
        if !entry.is_doomed() {
            let key = entry.key();
            self.doom_active_entry(&key);
        }
        for transaction in list {
            self.notifications.push_back(Box::new(move || {
                transaction.cache_io_callback(ERR_CACHE_RACE)
            }));
        }
    }

    /// `ProcessQueuedTransactions(entry)`.
    pub fn process_queued_transactions(&mut self, entry: &Rc<ActiveEntry>) {
        if entry.will_process_queued_transactions() {
            return;
        }
        entry.set_will_process_queued_transactions(true);
        let priority = entry.highest_priority();
        let handle = self.self_handle.clone();
        let entry = entry.clone();
        self.post(
            priority,
            Box::new(move || {
                handle.run(move |st| st.on_process_queued_transactions(entry));
            }),
        );
    }

    /// `ProcessAddToEntryQueue(entry)`.
    ///
    /// # Panics
    ///
    /// Panics if the add-to-entry queue is empty (`CHECK(!add_to_entry_queue()
    /// .empty())`).
    fn process_add_to_entry_queue_for(&mut self, entry: Rc<ActiveEntry>) {
        assert!(
            !entry.add_to_entry_queue_is_empty(),
            "ProcessAddToEntryQueue: the queue is empty"
        );
        if self.delay_add_transaction_to_entry_for_test {
            let priority = entry.highest_priority();
            let handle = self.self_handle.clone();
            self.post(
                priority,
                Box::new(move || {
                    handle.run(move |st| st.process_add_to_entry_queue_impl(entry));
                }),
            );
        } else {
            entry.process_add_to_entry_queue(&mut self.notifications);
        }
    }

    /// `ProcessAddToEntryQueueImpl(entry)`.
    fn process_add_to_entry_queue_impl(&mut self, entry: Rc<ActiveEntry>) {
        entry.process_add_to_entry_queue(&mut self.notifications);
    }

    /// `CanTransactionJoinExistingWriters(transaction)`.
    pub fn can_transaction_join_existing_writers(
        &self,
        transaction: &TransactionRef,
    ) -> ParallelWritingPattern {
        if transaction.method() != "GET" {
            return ParallelWritingPattern::NotJoinMethodNotGet;
        }
        if transaction.partial() {
            return ParallelWritingPattern::NotJoinRange;
        }
        if transaction.mode() == TransactionMode::READ {
            return ParallelWritingPattern::NotJoinReadOnly;
        }
        if let Some(info) = transaction.response_info() {
            if let Some(headers) = info.headers.as_ref() {
                if let Some(content_length) = headers.get_content_length() {
                    if let Some(disk_cache) = self.disk_cache.as_ref() {
                        let max_file_size = disk_cache.borrow().max_file_size();
                        if max_file_size >= 0 && content_length > max_file_size.unsigned_abs() {
                            return ParallelWritingPattern::NotJoinTooBigForCache;
                        }
                    }
                }
            }
        }
        ParallelWritingPattern::Join
    }

    /// `ProcessDoneHeadersQueue(entry)`.
    fn process_done_headers_queue(&mut self, entry: Rc<ActiveEntry>) {
        let Some(transaction) = entry.done_headers_front() else {
            return;
        };
        let pattern = self.can_transaction_join_existing_writers(&transaction);
        if entry.is_writing_in_progress() {
            let Some(writers) = entry.writers() else {
                return;
            };
            if pattern != ParallelWritingPattern::Join || !writers.can_join() {
                return;
            }
            self.add_transaction_to_writers(&entry, transaction.clone(), pattern);
        } else if transaction.mode().has_write() {
            if transaction.partial() {
                if entry.readers_is_empty() {
                    self.add_transaction_to_writers(&entry, transaction.clone(), pattern);
                } else {
                    return;
                }
            } else {
                transaction.write_mode_transaction_about_to_become_reader();
                entry.insert_reader(transaction.clone());
            }
        } else {
            entry.insert_reader(transaction.clone());
        }
        self.process_queued_transactions(&entry);
        entry.pop_done_headers_front();
        self.notifications
            .push_back(Box::new(move || transaction.cache_io_callback(OK)));
    }

    /// `AddTransactionToWriters`: makes the writers if there are none, then adds
    /// the transaction to them.
    fn add_transaction_to_writers(
        &mut self,
        entry: &Rc<ActiveEntry>,
        transaction: TransactionRef,
        pattern: ParallelWritingPattern,
    ) {
        if entry.writers().is_none() {
            let writers = self
                .writers_factory
                .create_writers(self.self_handle.clone(), entry.clone());
            entry.set_writers(Some(writers));
        }
        let Some(writers) = entry.writers() else {
            return;
        };
        let info = WritersInfo {
            partial: transaction.partial(),
            is_truncated: transaction.is_truncated(),
            response_info: transaction.response_info(),
        };
        let priority = transaction.priority();
        writers.add_transaction(transaction, pattern, priority, info);
    }

    /// `GetLoadStateForPendingTransaction(transaction)`.
    pub fn get_load_state_for_pending_transaction(
        &mut self,
        transaction: &TransactionRef,
    ) -> LoadState {
        let Some(entry) = self.live_active_entry(&transaction.key()) else {
            return LoadState::WaitingForCache;
        };
        match entry.writers() {
            None => LoadState::WaitingForCache,
            Some(writers) => writers.get_load_state(),
        }
    }

    /// `RemovePendingTransaction(transaction)`.
    pub fn remove_pending_transaction(&mut self, transaction: &TransactionRef) {
        let key = transaction.key();
        let mut found = false;
        if let Some(entry) = self.live_active_entry(&key) {
            found = entry.remove_pending_transaction(transaction);
        }
        if found {
            return;
        }
        if self.building_backend {
            if let Some(op) = self.pending_ops.get(&Vec::new()).cloned() {
                found = self.remove_pending_transaction_from_pending_op(&op, transaction);
            }
            if found {
                return;
            }
        }
        if let Some(op) = self.pending_ops.get(&key).cloned() {
            found = self.remove_pending_transaction_from_pending_op(&op, transaction);
        }
        if found {
            return;
        }
        let doomed: Vec<Rc<ActiveEntry>> = {
            let mut registry = self.entries.borrow_mut();
            let doomed = registry.doomed.iter().filter_map(Weak::upgrade).collect();
            registry.doomed.retain(|entry| entry.strong_count() > 0);
            doomed
        };
        for entry in doomed {
            if entry.remove_pending_transaction(transaction) {
                break;
            }
        }
    }

    /// `RemovePendingTransactionFromPendingOp`.
    fn remove_pending_transaction_from_pending_op(
        &self,
        pending_op: &Rc<RefCell<PendingOp>>,
        transaction: &TransactionRef,
    ) -> bool {
        let mut op = pending_op.borrow_mut();
        if let Some(writer) = op.writer.as_mut() {
            if writer.matches(transaction) {
                writer.clear_transaction();
                writer.clear_entry();
                return true;
            }
        }
        match op.pending_queue.iter().position(|w| w.matches(transaction)) {
            Some(index) => {
                op.pending_queue.remove(index);
                true
            }
            None => false,
        }
    }

    /// `MarkKeyNoStore(key)`.
    pub fn mark_key_no_store(&mut self, key: &[u8]) {
        let hash = self.sha256.sha256(key);
        self.keys_marked_no_store.put(hash);
    }

    /// `DidKeyLeadToNoStoreResponse(key)`.
    pub fn did_key_lead_to_no_store_response(&mut self, key: &[u8]) -> bool {
        let hash = self.sha256.sha256(key);
        self.keys_marked_no_store.get(&hash)
    }

    /// `MaybeLoadNoVarySearchCacheFromDisk()`.
    fn maybe_load_no_vary_search_cache_from_disk(&mut self) {
        if self.file_operations.is_none() || self.no_vary_search_cache.is_none() {
            return;
        }
        let Some(file_operations) = self.file_operations.take() else {
            return;
        };
        let max_size = self
            .no_vary_search_cache
            .as_ref()
            .map_or(0, |cache| cache.max_size());
        let handle = self.self_handle.clone();
        self.no_vary_search_cache_storage.load(
            file_operations,
            max_size,
            Box::new(move |result| {
                handle.run(move |st| st.on_no_vary_search_cache_load_complete(result));
            }),
        );
    }

    /// `OnProcessQueuedTransactions(entry)`.
    fn on_process_queued_transactions(&mut self, entry: Rc<ActiveEntry>) {
        entry.set_will_process_queued_transactions(false);
        if entry.done_headers_queue_is_empty() && entry.add_to_entry_queue_is_empty() {
            return;
        }
        if !entry.done_headers_queue_is_empty() {
            let can_add = match entry.writers() {
                None => true,
                Some(writers) => writers.can_add_writers().0,
            };
            if can_add {
                self.process_done_headers_queue(entry);
                return;
            }
        }
        if !entry.add_to_entry_queue_is_empty() {
            self.process_add_to_entry_queue_for(entry);
        }
    }

    /// `OnIOComplete(result, pending_op)`.
    fn on_io_complete(&mut self, mut result: Error, pending_op: &Rc<RefCell<PendingOp>>) {
        let Some(operation) = pending_op.borrow().writer.as_ref().map(|w| w.operation) else {
            return;
        };
        if operation == WorkItemOperation::CreateBackend {
            self.on_backend_created(result, pending_op);
            return;
        }
        let Some(item) = pending_op.borrow_mut().writer.take() else {
            return;
        };
        let mut try_restart_requests = false;
        let mut entry: Option<Rc<ActiveEntry>> = None;
        let mut key: Vec<u8> = Vec::new();
        if result == OK {
            if operation == WorkItemOperation::DoomEntry {
                try_restart_requests = true;
            } else if item.is_valid() {
                key = pending_op.borrow().key.clone();
                let (disk_entry, opened) = {
                    let mut op = pending_op.borrow_mut();
                    (op.entry.take(), op.entry_opened)
                };
                match disk_entry {
                    Some(disk_entry) => match self.activate_entry(disk_entry, opened) {
                        Ok(activated) => entry = Some(activated),
                        Err(mut closed) => {
                            closed.close();
                            result = ERR_CACHE_RACE;
                            try_restart_requests = true;
                        }
                    },
                    None => {
                        result = ERR_CACHE_RACE;
                        try_restart_requests = true;
                    }
                }
            } else {
                let mut op = pending_op.borrow_mut();
                if let Some(mut disk_entry) = op.entry.take() {
                    if !op.entry_opened {
                        disk_entry.doom();
                    }
                    disk_entry.close();
                }
                try_restart_requests = true;
            }
        }
        let pending_items = std::mem::take(&mut pending_op.borrow_mut().pending_queue);
        self.delete_pending_op(pending_op);
        item.notify_transaction(result, entry.clone(), &mut self.notifications);
        if pending_items.is_empty() {
            return;
        }
        let mut waiting = WaitingItems {
            items: pending_items,
            operation,
            result,
            key,
            entry,
            try_restart_requests,
        };
        // Each callback runs before the next item is looked at, because it may
        // doom the entry.
        let handle = self.self_handle.clone();
        self.notifications.push_back(Box::new(move || {
            while let Some(item) = waiting.items.pop_front() {
                let waiting = &mut waiting;
                if handle
                    .with(|st| st.notify_waiting_item(item, waiting))
                    .is_none()
                {
                    return;
                }
            }
        }));
    }

    /// One round of the loop at the end of `OnIOComplete`.
    fn notify_waiting_item(&mut self, item: WorkItem, waiting: &mut WaitingItems) {
        if item.operation == WorkItemOperation::DoomEntry {
            waiting.try_restart_requests = true;
        } else if waiting.result == OK {
            waiting.entry = self.get_active_entry(&waiting.key);
            if waiting.entry.is_none() {
                waiting.try_restart_requests = true;
            }
        }
        if waiting.try_restart_requests {
            item.notify_transaction(ERR_CACHE_RACE, None, &mut self.notifications);
            return;
        }
        match item.operation {
            WorkItemOperation::CreateEntry => {
                if waiting.result == OK {
                    item.notify_transaction(
                        ERR_CACHE_CREATE_FAILURE,
                        None,
                        &mut self.notifications,
                    );
                } else if waiting.operation != WorkItemOperation::CreateEntry
                    && waiting.operation != WorkItemOperation::OpenOrCreateEntry
                {
                    item.notify_transaction(ERR_CACHE_RACE, None, &mut self.notifications);
                    waiting.try_restart_requests = true;
                } else {
                    item.notify_transaction(
                        waiting.result,
                        waiting.entry.clone(),
                        &mut self.notifications,
                    );
                }
            }
            WorkItemOperation::OpenOrCreateEntry => {
                if (waiting.operation == WorkItemOperation::OpenEntry
                    || waiting.operation == WorkItemOperation::CreateEntry)
                    && waiting.result != OK
                {
                    item.notify_transaction(ERR_CACHE_RACE, None, &mut self.notifications);
                    waiting.try_restart_requests = true;
                } else {
                    item.notify_transaction(
                        waiting.result,
                        waiting.entry.clone(),
                        &mut self.notifications,
                    );
                }
            }
            _ => {
                if waiting.operation == WorkItemOperation::CreateEntry && waiting.result != OK {
                    item.notify_transaction(ERR_CACHE_RACE, None, &mut self.notifications);
                    waiting.try_restart_requests = true;
                } else {
                    item.notify_transaction(
                        waiting.result,
                        waiting.entry.clone(),
                        &mut self.notifications,
                    );
                }
            }
        }
    }

    /// `OnBackendCreated(result, pending_op)`.
    fn on_backend_created(&mut self, result: Error, pending_op: &Rc<RefCell<PendingOp>>) {
        let Some(mut item) = pending_op.borrow_mut().writer.take() else {
            return;
        };
        if self.backend_factory.is_some() {
            self.backend_factory = None;
            if result == OK {
                let backend = pending_op.borrow_mut().backend.take();
                self.disk_cache = backend.map(|backend| Rc::new(RefCell::new(backend)));
                if let Some(disk_cache) = self.disk_cache.as_ref() {
                    let max_file_size = disk_cache.borrow().max_file_size();
                    self.histograms
                        .record("HttpCache.MaxFileSizeOnInit", max_file_size / 1024);
                }
                self.maybe_load_no_vary_search_cache_from_disk();
            }
        }
        let pending_item = pending_op.borrow_mut().pending_queue.pop_front();
        if let Some(pending_item) = pending_item {
            pending_op.borrow_mut().writer = Some(pending_item);
            let handle = self.self_handle.clone();
            let op = pending_op.clone();
            let runner = self.task_runner.clone();
            self.notifications.push_back(Box::new(move || {
                runner.post_task(
                    RequestPriority::Lowest,
                    Box::new(move || {
                        handle.run(move |st| st.on_backend_created(result, &op));
                    }),
                );
            }));
        } else {
            self.building_backend = false;
            self.delete_pending_op(pending_op);
        }
        if !item.do_callback(result, &mut self.notifications) {
            item.notify_transaction(result, None, &mut self.notifications);
        }
    }

    /// `OnNoVarySearchCacheLoadComplete(result)`.
    fn on_no_vary_search_cache_load_complete(
        &mut self,
        result: Option<Box<dyn NoVarySearchCache>>,
    ) {
        let Some(mut loaded) = result else {
            return;
        };
        if let Some(provisional) = self.no_vary_search_cache.as_ref() {
            self.histograms.record(
                "HttpCache.NoVarySearch.EntriesAddedDuringLoading",
                provisional.size() as i64,
            );
        }
        let provisional = self.no_vary_search_cache.take();
        if let Some(provisional) = provisional.as_ref() {
            loaded.merge_from(provisional.as_ref());
        }
        let max_size = HTTP_CACHE_NO_VARY_SEARCH_CACHE_MAX_ENTRIES.get(&self.features);
        if max_size >= 1 {
            loaded.set_max_size(max_size);
        }
        self.no_vary_search_cache = Some(loaded);
    }

    /// `OnExternalCacheHitForRequest(request_info)`.
    fn on_external_cache_hit_for_request(&self, request_info: &HttpRequestInfo) {
        let Some(key) =
            generate_cache_key_for_request(request_info, None, &self.features, &*self.registry)
        else {
            return;
        };
        if let Some(disk_cache) = self.disk_cache.as_ref() {
            disk_cache.borrow_mut().on_external_cache_hit(&key);
        }
    }

    /// `OnExternalCacheHit(url, http_method, network_isolation_key,
    /// used_credentials)`.
    pub fn on_external_cache_hit(
        &mut self,
        url: &GURL,
        http_method: &str,
        network_isolation_key: &NetworkIsolationKey,
        used_credentials: bool,
    ) {
        if self.disk_cache.is_none() || self.mode == Mode::Disable {
            return;
        }
        let mut request_info = HttpRequestInfo {
            url: url.clone(),
            method: http_method.to_owned(),
            network_isolation_key: network_isolation_key.clone(),
            network_anonymization_key: NetworkAnonymizationKey::create_from_network_isolation_key(
                network_isolation_key,
            ),
            is_subframe_document_resource: false,
            is_main_frame_navigation: false,
            initiator: None,
            ..HttpRequestInfo::default()
        };
        if self
            .features
            .is_enabled(&SPLIT_CACHE_BY_INCLUDE_CREDENTIALS)
        {
            if !used_credentials {
                request_info.load_flags &= LOAD_DO_NOT_SAVE_COOKIES;
            } else {
                // Same expression as the C++ code, not corrected here.
                request_info.load_flags |= !LOAD_DO_NOT_SAVE_COOKIES;
            }
        }
        self.on_external_cache_hit_for_request(&request_info);
        let lookup = self
            .no_vary_search_cache
            .as_mut()
            .and_then(|cache| cache.lookup(&request_info));
        if let Some(result) = lookup {
            request_info.url = result.original_url;
            self.on_external_cache_hit_for_request(&request_info);
        }
    }

    /// `ClearNoVarySearchCache(filter_type, origins, domains, delete_begin,
    /// delete_end)`.
    #[allow(clippy::mutable_key_type)]
    pub fn clear_no_vary_search_cache(
        &mut self,
        filter_type: UrlFilterType,
        origins: &BTreeSet<Origin>,
        domains: &BTreeSet<String>,
        delete_begin: Time,
        delete_end: Time,
    ) {
        let cleared = match self.no_vary_search_cache.as_mut() {
            None => return,
            Some(cache) => {
                cache.clear_data(filter_type, origins, domains, delete_begin, delete_end)
            }
        };
        if cleared {
            self.no_vary_search_cache_storage.take_snapshot();
        }
    }

    /// `AddInvalidationFilter(filter)`.
    ///
    /// # Panics
    ///
    /// Panics if the filter's begin time is after its end time
    /// (`CHECK_LE(filter.begin_time, filter.end_time)`).
    pub fn add_invalidation_filter(&mut self, filter: InvalidationFilter) {
        assert!(
            filter.begin_time <= filter.end_time,
            "AddInvalidationFilter: begin after end"
        );
        self.histograms.record(
            "Net.HttpCache.LogicalInvalidation.ActiveFilterCountOnAddition",
            self.invalidation_filters.len() as i64,
        );
        let max_filters = usize::try_from(
            LOGICAL_CLEAR_HTTP_CACHE_MAX_FILTERS
                .get(&self.features)
                .max(1),
        )
        .unwrap_or(1);
        let mut evicted = false;
        if self.invalidation_filters.len() >= max_filters {
            evicted = true;
            self.invalidation_filters.remove(0);
        }
        self.histograms.record(
            "Net.HttpCache.LogicalInvalidation.FilterCapEvicted",
            i64::from(evicted),
        );
        self.invalidation_filters.push(filter);
        if !self
            .features
            .is_enabled(&LOGICAL_CLEAR_HTTP_CACHE_DOOM_ACTIVE_ENTRIES_AND_CAP_END_TIME)
        {
            return;
        }
        let Some(added) = self.invalidation_filters.last().cloned() else {
            return;
        };
        let mut keys_to_doom: Vec<Vec<u8>> = Vec::new();
        {
            let registry = self.entries.borrow();
            for (key, weak) in registry.active.iter() {
                let Some(entry) = weak.upgrade() else {
                    continue;
                };
                let last_used = entry.with_disk_entry(|disk| disk.get_last_used());
                if last_used < added.begin_time || last_used >= added.end_time {
                    continue;
                }
                let url = gurl_from_bytes(get_resource_url_from_http_cache_key(key));
                if url.is_valid() && added.matches(&url, last_used, &*self.registry) {
                    keys_to_doom.push(key.clone());
                }
            }
        }
        for key in keys_to_doom {
            self.doom_active_entry(&key);
        }
    }

    /// `RemoveInvalidationFilter(filter)`.
    pub fn remove_invalidation_filter(&mut self, filter: &InvalidationFilter) {
        let Some(index) = self.invalidation_filters.iter().position(|f| f == filter) else {
            return;
        };
        let context = if self.invalidation_filters[index].was_loaded_from_disk {
            InvalidationFilterClearContext::RecoveredAfterCrash
        } else {
            InvalidationFilterClearContext::SameSession
        };
        self.histograms.record(
            "Net.HttpCache.LogicalInvalidation.ClearContext",
            context as i64,
        );
        self.invalidation_filters.remove(index);
    }

    /// `IsInvalidated(entry)`.
    pub fn is_invalidated(&self, entry: &dyn Entry) -> bool {
        if !self.features.is_enabled(&LOGICAL_CLEAR_HTTP_CACHE) {
            return false;
        }
        if self.invalidation_filters.is_empty() {
            return false;
        }
        let mut parsed_url: Option<GURL> = None;
        for filter in &self.invalidation_filters {
            let last_used = entry.get_last_used();
            if last_used < filter.begin_time || last_used >= filter.end_time {
                continue;
            }
            if parsed_url.is_none() {
                let key = entry.get_key();
                let url = gurl_from_bytes(get_resource_url_from_http_cache_key(&key));
                if !url.is_valid() {
                    self.record_match_result(LogicalInvalidationMatchResult::Unmatched);
                    return false;
                }
                parsed_url = Some(url);
            }
            let Some(url) = parsed_url.as_ref() else {
                return false;
            };
            if does_url_match_filter(
                filter.filter_type,
                &filter.origins,
                &filter.domains,
                url,
                &*self.registry,
            ) {
                self.record_match_result(LogicalInvalidationMatchResult::MatchedStale);
                if filter.was_loaded_from_disk {
                    self.histograms.record(
                        "Net.HttpCache.LogicalInvalidation.StaleDataProtectedAfterCrash",
                        1,
                    );
                }
                return true;
            }
        }
        self.record_match_result(LogicalInvalidationMatchResult::Unmatched);
        false
    }

    /// Records `Net.HttpCache.LogicalInvalidation.MatchResult`.
    fn record_match_result(&self, result: LogicalInvalidationMatchResult) {
        self.histograms.record(
            "Net.HttpCache.LogicalInvalidation.MatchResult",
            result as i64,
        );
    }

    /// `SetMaxBytes(max_bytes, force_initialization)`. The size is clamped to
    /// `[1, INT_MAX]`.
    pub fn set_max_bytes(&mut self, max_bytes: i64, force_initialization: bool) {
        let max_bytes = max_bytes.clamp(1, i64::from(i32::MAX));
        if let Some(factory) = self.backend_factory.as_mut() {
            factory.set_max_bytes(max_bytes as i32);
        }
        let backend_started_or_starting = self.disk_cache.is_some() || self.building_backend;
        self.histograms.record(
            "HttpCache.SetMaxBytes.BackendStartedOrStarting",
            i64::from(backend_started_or_starting),
        );
        if !(backend_started_or_starting || force_initialization) {
            return;
        }
        let callback: GetBackendCallback = Box::new(move |result: GetBackendResult| {
            match (result.0 == OK, result.1) {
                (true, Some(backend)) => backend.borrow_mut().set_max_bytes(max_bytes),
                _ => {
                    // LOG(WARNING): the cache could not get its backend.
                }
            }
        });
        let result = self.get_backend(callback);
        if result.0 == ERR_IO_PENDING {
            return;
        }
        match (result.0 == OK, result.1) {
            (true, Some(backend)) => backend.borrow_mut().set_max_bytes(max_bytes),
            _ => {
                // LOG(WARNING): the cache could not get its backend.
            }
        }
    }

    /// `CreateTransaction(priority)`: the backend is made if it is not, and
    /// the transaction gets the test flags of the cache.
    pub fn create_transaction(&mut self, priority: RequestPriority) -> TransactionRef {
        if self.disk_cache.is_none() {
            self.create_backend(None);
        }
        let flags = TransactionTestFlags {
            bypass_lock: self.bypass_lock_for_test,
            bypass_lock_after_headers: self.bypass_lock_after_headers_for_test,
            fail_conditionalization: self.fail_conditionalization_for_test,
        };
        let factory = self.transaction_factory.clone();
        factory.create_transaction(priority, self.self_handle.clone(), flags)
    }

    /// `CloseAllConnections(net_error, net_log_reason_utf8)`.
    pub fn close_all_connections(&mut self, net_error: Error, net_log_reason_utf8: &str) {
        if let Some(session) = self.network_layer.get_session() {
            session.close_all_connections(net_error, net_log_reason_utf8);
        }
    }

    /// `CloseIdleConnections(net_log_reason_utf8)`.
    pub fn close_idle_connections(&mut self, net_log_reason_utf8: &str) {
        if let Some(session) = self.network_layer.get_session() {
            session.close_idle_connections(net_log_reason_utf8);
        }
    }

    /// `HttpCache::AddInvalidationFilter`'s counterpart on the state: the
    /// filters that the cache holds.
    pub fn invalidation_filters(&self) -> &[InvalidationFilter] {
        &self.invalidation_filters
    }
}

/// `net::HttpCache`: a cache of HTTP responses in a disk cache backend. The
/// transaction and the network layer are supplied by the caller (see
/// [`HttpCacheDeps`]).
pub struct HttpCache {
    shared: Rc<Shared>,
}

impl HttpCache {
    /// `HttpCache::HttpCache`.
    pub fn new(deps: HttpCacheDeps) -> Self {
        G_INIT_CACHE.with(|g| g.set(true));
        let mut deps = deps;
        let net_log = deps
            .network_layer
            .get_session()
            .and_then(|session| session.net_log());
        let shared = Rc::new_cyclic(|weak: &Weak<Shared>| {
            let handle = CacheHandle {
                shared: weak.clone(),
            };
            Shared {
                state: RefCell::new(CacheState::new(handle, deps, net_log)),
                inbox: RefCell::new(VecDeque::new()),
                alive: Cell::new(true),
            }
        });
        let cache = Self { shared };
        cache.with(|state| state.initialize_backend_early());
        cache
    }

    /// Runs `f` on the state, then runs the queued work.
    fn with<R>(&self, f: impl FnOnce(&mut CacheState) -> R) -> R {
        let result = {
            let mut state = self.shared.state.borrow_mut();
            f(&mut state)
        };
        pump(&self.shared);
        result
    }

    /// `GetWeakPtr()`: a handle that the transactions and the writers keep.
    pub fn weak_handle(&self) -> CacheHandle {
        CacheHandle {
            shared: Rc::downgrade(&self.shared),
        }
    }

    /// `GetCache()`: the cache itself.
    pub fn get_cache(&self) -> &HttpCache {
        self
    }

    /// `network_layer()`. The network layer is used through the closure, so
    /// that it is not borrowed while the cache is.
    pub fn with_network_layer<R>(&self, f: impl FnOnce(&mut dyn NetworkLayer) -> R) -> R {
        self.with(|state| f(state.network_layer.as_mut()))
    }

    /// `GetSession()`, through the closure. `None` where C++ returns null.
    pub fn with_session<R>(&self, f: impl FnOnce(&mut dyn NetworkSession) -> R) -> Option<R> {
        self.with(|state| state.network_layer.get_session().map(f))
    }

    /// `SetHttpNetworkTransactionFactoryForTesting`: swaps the network layer, and
    /// returns the old one.
    pub fn set_network_layer_for_testing(
        &self,
        new_network_layer: Box<dyn NetworkLayer>,
    ) -> Box<dyn NetworkLayer> {
        self.with(|state| std::mem::replace(&mut state.network_layer, new_network_layer))
    }

    /// `GetBackend(callback)`.
    pub fn get_backend(&self, callback: GetBackendCallback) -> GetBackendResult {
        self.with(|state| state.get_backend(callback))
    }

    /// `GetCurrentBackend()`.
    pub fn get_current_backend(&self) -> Option<BackendHandle> {
        self.with(|state| state.get_current_backend())
    }

    /// `ParseResponseInfo(data, response_info, response_truncated)`. `deps`
    /// supplies the proxy and certificate parsing of the response info.
    pub fn parse_response_info(
        deps: &dyn HttpResponseInfoDeps,
        data: &[u8],
        response_info: &mut HttpResponseInfo,
        response_truncated: &mut bool,
    ) -> bool {
        let iter = chromium_base::pickle::PickleIterator::with_data(data);
        response_info.init_from_pickle(deps, iter, response_truncated)
    }

    /// `set_mode(value)`.
    pub fn set_mode(&self, value: Mode) {
        self.with(|state| state.mode = value);
    }

    /// `mode()`.
    pub fn mode(&self) -> Mode {
        self.with(|state| state.mode)
    }

    /// `SetClockForTesting(clock)`.
    pub fn set_clock_for_testing(&self, clock: Rc<dyn Clock>) {
        self.with(|state| state.clock = clock);
    }

    /// `clock()`.
    pub fn clock(&self) -> Rc<dyn Clock> {
        self.with(|state| state.clock.clone())
    }

    /// `CloseAllConnections(net_error, net_log_reason_utf8)`.
    pub fn close_all_connections(&self, net_error: Error, net_log_reason_utf8: &str) {
        self.with(|state| state.close_all_connections(net_error, net_log_reason_utf8));
    }

    /// `CloseIdleConnections(net_log_reason_utf8)`.
    pub fn close_idle_connections(&self, net_log_reason_utf8: &str) {
        self.with(|state| state.close_idle_connections(net_log_reason_utf8));
    }

    /// `OnExternalCacheHit(url, http_method, network_isolation_key,
    /// include_credentials)`.
    pub fn on_external_cache_hit(
        &self,
        url: &GURL,
        http_method: &str,
        network_isolation_key: &NetworkIsolationKey,
        used_credentials: bool,
    ) {
        self.with(|state| {
            state.on_external_cache_hit(url, http_method, network_isolation_key, used_credentials)
        });
    }

    /// `ClearNoVarySearchCache`.
    #[allow(clippy::mutable_key_type)]
    pub fn clear_no_vary_search_cache(
        &self,
        filter_type: UrlFilterType,
        origins: &BTreeSet<Origin>,
        domains: &BTreeSet<String>,
        delete_begin: Time,
        delete_end: Time,
    ) {
        self.with(|state| {
            state.clear_no_vary_search_cache(
                filter_type,
                origins,
                domains,
                delete_begin,
                delete_end,
            )
        });
    }

    /// `AddInvalidationFilter(filter)`.
    pub fn add_invalidation_filter(&self, filter: InvalidationFilter) {
        self.with(|state| state.add_invalidation_filter(filter));
    }

    /// `RemoveInvalidationFilter(filter)`.
    pub fn remove_invalidation_filter(&self, filter: &InvalidationFilter) {
        self.with(|state| state.remove_invalidation_filter(filter));
    }

    /// `GetInvalidationFilterCountForTesting()`.
    pub fn get_invalidation_filter_count_for_testing(&self) -> usize {
        self.with(|state| state.invalidation_filters().len())
    }

    /// `invalidation_filters()`, as a copy.
    pub fn invalidation_filters(&self) -> Vec<InvalidationFilter> {
        self.with(|state| state.invalidation_filters().to_vec())
    }

    /// `IsInvalidated(entry)`.
    pub fn is_invalidated(&self, entry: &dyn Entry) -> bool {
        self.with(|state| state.is_invalidated(entry))
    }

    /// `SetMaxBytes(max_bytes, force_initialization)`.
    pub fn set_max_bytes(&self, max_bytes: i64, force_initialization: bool) {
        self.with(|state| state.set_max_bytes(max_bytes, force_initialization));
    }

    /// `SimulateCacheLockTimeoutForTesting()`.
    pub fn simulate_cache_lock_timeout_for_testing(&self) {
        self.with(|state| state.bypass_lock_for_test = true);
    }

    /// `set_compression_max_size_for_testing(max_size)`.
    pub fn set_compression_max_size_for_testing(&self, max_size: i64) {
        self.with(|state| state.compression_max_size_for_testing = Some(max_size));
    }

    /// `compression_max_size_for_testing()`.
    pub fn compression_max_size_for_testing(&self) -> Option<i64> {
        self.with(|state| state.compression_max_size_for_testing)
    }

    /// `SimulateCacheLockTimeoutAfterHeadersForTesting()`.
    pub fn simulate_cache_lock_timeout_after_headers_for_testing(&self) {
        self.with(|state| state.bypass_lock_after_headers_for_test = true);
    }

    /// `DelayAddTransactionToEntryForTesting()`.
    pub fn delay_add_transaction_to_entry_for_testing(&self) {
        self.with(|state| state.delay_add_transaction_to_entry_for_test = true);
    }

    /// `FailConditionalizationForTest()`.
    pub fn fail_conditionalization_for_test(&self) {
        self.with(|state| state.fail_conditionalization_for_test = true);
    }

    /// `CreateTransaction(priority)`.
    pub fn create_transaction(&self, priority: RequestPriority) -> TransactionRef {
        self.with(|state| state.create_transaction(priority))
    }

    /// `GetLoadStateForPendingTransaction` is used by the transactions. This is
    /// the cache-level counterpart for tests.
    pub fn get_load_state_for_pending_transaction(
        &self,
        transaction: &TransactionRef,
    ) -> LoadState {
        self.with(|state| state.get_load_state_for_pending_transaction(transaction))
    }

    /// `MarkKeyNoStore(key)`, which the transactions call.
    pub fn mark_key_no_store(&self, key: &[u8]) {
        self.with(|state| state.mark_key_no_store(key));
    }

    /// `DidKeyLeadToNoStoreResponse(key)`.
    pub fn did_key_lead_to_no_store_response(&self, key: &[u8]) -> bool {
        self.with(|state| state.did_key_lead_to_no_store_response(key))
    }

    /// `DoomMainEntryForUrl`.
    pub fn doom_main_entry_for_url(
        &self,
        url: &GURL,
        isolation_key: &NetworkIsolationKey,
        is_subframe_document_resource: bool,
        is_main_frame_navigation: bool,
        initiator: Option<Origin>,
    ) {
        self.with(|state| {
            state.doom_main_entry_for_url(
                url,
                isolation_key,
                is_subframe_document_resource,
                is_main_frame_navigation,
                initiator,
            )
        });
    }

    /// `HttpCache::GetResourceURLFromHttpCacheKey`, as a method.
    pub fn get_resource_url_from_http_cache_key(key: &[u8]) -> &[u8] {
        get_resource_url_from_http_cache_key(key)
    }
}

impl Drop for HttpCache {
    /// `~HttpCache`.
    fn drop(&mut self) {
        self.shared.alive.set(false);
        // If the cache is busy, the outer `pump` tears it down when the
        // operation ends.
        if let Ok(mut state) = self.shared.state.try_borrow_mut() {
            state.teardown();
        }
    }
}

#[cfg(test)]
#[path = "http_cache_unittest.rs"]
mod http_cache_unittest;

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use net_base_s1::registry_controlled_domain::SuffixMatch;
    use net_base_s2::net_error_list::ERR_FAILED as TEST_ERR_FAILED;
    use net_base_s4::cache_type::CacheType as TestCacheType;
    use net_base_s4::io_buffer::IOBuffer;
    use net_http_s4::disk_cache::BackendResult as TestBackendResult;
    use net_http_s4::disk_cache::{RangeResult, RangeResultCallback};

    /// A suffix list with no rules, so every domain is its own host.
    pub(super) struct NoSuffixes;

    impl SuffixSet for NoSuffixes {
        fn lookup_suffix_in_reversed_set<'h>(
            &self,
            _include_private: bool,
            _host: &'h str,
        ) -> Option<SuffixMatch<'h>> {
            None
        }
    }

    /// A digest that is cheap and deterministic. The tests do not depend on
    /// its value, only on its being the same for the same key.
    struct FakeSha256;

    impl Sha256 for FakeSha256 {
        fn sha256(&self, data: &[u8]) -> [u8; 32] {
            let mut out = [0u8; 32];
            for (index, byte) in data.iter().enumerate() {
                out[index % 32] ^= *byte;
            }
            out
        }
    }

    struct FakeNetworkLayer;

    impl NetworkLayer for FakeNetworkLayer {
        fn get_session(&mut self) -> Option<&mut dyn NetworkSession> {
            None
        }
    }

    /// A transaction that records the results of its I/O callbacks.
    struct FakeTransaction {
        id: u64,
        key: Vec<u8>,
        results: RefCell<Vec<Error>>,
    }

    impl CacheTransaction for FakeTransaction {
        fn id(&self) -> u64 {
            self.id
        }
        fn key(&self) -> Vec<u8> {
            self.key.clone()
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
        }
        fn reset_cache_pending_state(&self) {}
        fn cancel_entry_lock_timeout(&self) {}
        fn write_mode_transaction_about_to_become_reader(&self) {}
        fn set_validating_cannot_proceed(&self) {}
    }

    struct FakeTransactionFactory;

    impl CacheTransactionFactory for FakeTransactionFactory {
        fn create_transaction(
            &self,
            _priority: RequestPriority,
            _cache: CacheHandle,
            _flags: TransactionTestFlags,
        ) -> TransactionRef {
            Rc::new(FakeTransaction {
                id: 1,
                key: Vec::new(),
                results: RefCell::new(Vec::new()),
            })
        }
    }

    struct FakeWriters;

    impl Writers for FakeWriters {
        fn can_add_writers(&self) -> (bool, ParallelWritingPattern) {
            (true, ParallelWritingPattern::Join)
        }
        fn add_transaction(
            &self,
            _transaction: TransactionRef,
            _pattern: ParallelWritingPattern,
            _priority: RequestPriority,
            _info: WritersInfo,
        ) {
        }
        fn has_transaction(&self, _transaction: &TransactionRef) -> bool {
            false
        }
        fn is_empty(&self) -> bool {
            true
        }
        fn get_transactions_count(&self) -> usize {
            0
        }
        fn remove_transaction(&self, _transaction: &TransactionRef, _success: bool) {}
        fn can_join(&self) -> bool {
            true
        }
        fn priority(&self) -> RequestPriority {
            RequestPriority::Lowest
        }
        fn get_load_state(&self) -> LoadState {
            LoadState::WaitingForCache
        }
    }

    struct FakeWritersFactory;

    impl WritersFactory for FakeWritersFactory {
        fn create_writers(&self, _cache: CacheHandle, _entry: Rc<ActiveEntry>) -> Rc<dyn Writers> {
            Rc::new(FakeWriters)
        }
    }

    struct FakeNoVarySearchCache {
        max_size: usize,
    }

    impl NoVarySearchCache for FakeNoVarySearchCache {
        fn lookup(&mut self, _request_info: &HttpRequestInfo) -> Option<NoVarySearchLookupResult> {
            None
        }
        fn clear_data(
            &mut self,
            _filter_type: UrlFilterType,
            _origins: &BTreeSet<Origin>,
            _domains: &BTreeSet<String>,
            _delete_begin: Time,
            _delete_end: Time,
        ) -> bool {
            false
        }
        fn max_size(&self) -> usize {
            self.max_size
        }
        fn size(&self) -> usize {
            0
        }
        fn set_max_size(&mut self, max_size: usize) {
            self.max_size = max_size;
        }
        fn merge_from(&mut self, _other: &dyn NoVarySearchCache) {}
    }

    struct FakeNoVarySearchStorage;

    impl NoVarySearchCacheStorage for FakeNoVarySearchStorage {
        fn load(
            &mut self,
            _file_operations: Box<dyn NoVarySearchCacheStorageFileOperations>,
            _max_size: usize,
            callback: Box<dyn FnOnce(Option<Box<dyn NoVarySearchCache>>)>,
        ) {
            callback(None);
        }
        fn take_snapshot(&mut self) {}
    }

    struct FakeNoVarySearchFactory;

    impl NoVarySearchCacheFactory for FakeNoVarySearchFactory {
        fn create_cache(&self, max_entries: usize) -> Box<dyn NoVarySearchCache> {
            Box::new(FakeNoVarySearchCache {
                max_size: max_entries,
            })
        }
        fn create_storage(&self) -> Box<dyn NoVarySearchCacheStorage> {
            Box::new(FakeNoVarySearchStorage)
        }
    }

    /// Runs posted tasks at once. The cache posts its work after the state
    /// borrow is released, so this does not re-enter the state.
    struct ImmediateTaskRunner;

    impl TaskRunner for ImmediateTaskRunner {
        fn post_task(&self, _priority: RequestPriority, task: Box<dyn FnOnce()>) {
            task();
        }
    }

    /// The backend callback that a test can finish later.
    type SharedBackendCallback = Rc<RefCell<Option<Box<dyn FnOnce(TestBackendResult)>>>>;

    /// A backend factory whose backend creation can be finished by the test.
    /// `pending` says whether `create_backend` answers later.
    struct TestBackendFactory {
        pending: bool,
        stored: SharedBackendCallback,
    }

    impl BackendFactory for TestBackendFactory {
        fn create_backend(
            &mut self,
            _net_log: Option<Rc<NetLog>>,
            callback: BackendResultCallback,
        ) -> TestBackendResult {
            if self.pending {
                *self.stored.borrow_mut() = Some(callback);
                return TestBackendResult {
                    net_error: ERR_IO_PENDING,
                    backend: None,
                };
            }
            TestBackendResult {
                net_error: TEST_ERR_FAILED,
                backend: None,
            }
        }

        fn get_cache_type(&self) -> Option<TestCacheType> {
            Some(TestCacheType::DiskCache)
        }
    }

    pub(super) fn test_deps(factory: Box<dyn BackendFactory>) -> HttpCacheDeps {
        HttpCacheDeps {
            network_layer: Box::new(FakeNetworkLayer),
            backend_factory: Some(factory),
            file_operations: None,
            transaction_factory: Rc::new(FakeTransactionFactory),
            writers_factory: Rc::new(FakeWritersFactory),
            no_vary_search_factory: Rc::new(FakeNoVarySearchFactory),
            task_runner: Rc::new(ImmediateTaskRunner),
            scheduler_task_runner: Rc::new(ImmediateTaskRunner),
            sha256: Rc::new(FakeSha256),
            registry: Rc::new(NoSuffixes),
            clock: Rc::new(TestClock::default()),
            histograms: Histograms::default(),
            features: FeatureList::default(),
        }
    }

    fn test_key_input<'a>(url: &'a GURL, nik: &'a NetworkIsolationKey) -> CacheKeyInput<'a> {
        CacheKeyInput {
            url,
            load_flags: 0,
            network_isolation_key: nik,
            upload_data_identifier: None,
            is_subframe_document_resource: false,
            is_mainframe_navigation: false,
            is_shared_resource: false,
            initiator: None,
            include_url: true,
        }
    }

    #[test]
    fn resource_url_from_http_cache_key_table() {
        let cases: &[(&[u8], &[u8])] = &[
            (b"0/0/https://a.com/", b"https://a.com/"),
            (b"0/0/https://a.com/path", b"https://a.com/path"),
            (b"0/0/https://a.com/?query", b"https://a.com/?query"),
            (b"0/0/https://a.com/#fragment", b"https://a.com/#fragment"),
            (b"0/0/_dk_s_ https://a.com/", b"https://a.com/"),
            (
                b"0/0/_dk_https://a.com https://b.com https://c.com/",
                b"https://c.com/",
            ),
            (
                b"0/0/_dk_shttps://a.com https://b.com https://c.com/",
                b"https://c.com/",
            ),
            (b"", b""),
            (b"0/a.com", b""),
            (b"https://a.com/", b"a.com/"),
            (b"0/https://a.com/", b"/a.com/"),
            (b"0/0/_dk_https://a.com", b""),
        ];
        for (input, output) in cases {
            assert_eq!(
                get_resource_url_from_http_cache_key(input),
                *output,
                "input {:?}",
                String::from_utf8_lossy(input)
            );
        }
    }

    #[test]
    fn non_split_key_ends_with_url() {
        let features = FeatureList::default();
        let url = url_parse_s1::gurl("https://a.com/");
        let nik = NetworkIsolationKey::default();
        let key = generate_cache_key(&test_key_input(&url, &nik), &features, &NoSuffixes);
        let key = key.unwrap_or_default();
        assert!(key.ends_with(b"https://a.com/"));
        assert!(!key.starts_with(DOUBLE_KEY_PREFIX));
    }

    #[test]
    fn key_for_request_matches_key_input_form() {
        let features = FeatureList::default();
        let url = url_parse_s1::gurl("https://a.com/x");
        let nik = NetworkIsolationKey::default();
        let input = test_key_input(&url, &nik);
        let direct = generate_cache_key(&input, &features, &NoSuffixes);
        let request = HttpRequestInfo {
            url: url.clone(),
            ..HttpRequestInfo::default()
        };
        let via_request = generate_cache_key_for_request(&request, None, &features, &NoSuffixes);
        assert_eq!(direct, via_request);
    }

    #[test]
    fn invalidation_filters_order_ignores_loaded_flag() {
        let base = InvalidationFilter {
            begin_time: Time::default(),
            end_time: Time::default(),
            filter_type: UrlFilterType::TrueIfMatches,
            origins: BTreeSet::new(),
            domains: BTreeSet::new(),
            was_loaded_from_disk: false,
        };
        let loaded = InvalidationFilter {
            was_loaded_from_disk: true,
            ..base.clone()
        };
        assert!(base == loaded);
        assert!(base.cmp(&loaded) == std::cmp::Ordering::Equal);
    }

    #[test]
    #[allow(clippy::mutable_key_type)]
    fn origin_filter_matches_its_origin_only() {
        let origin = Origin::create(&Url::default(), &url_parse_s1::gurl("https://a.com/"));
        let mut origins = BTreeSet::new();
        origins.insert(origin);
        let domains = BTreeSet::new();
        let inside = url_parse_s1::gurl("https://a.com/page");
        let outside = url_parse_s1::gurl("https://b.com/");
        assert!(does_url_match_filter(
            UrlFilterType::TrueIfMatches,
            &origins,
            &domains,
            &inside,
            &NoSuffixes,
        ));
        assert!(!does_url_match_filter(
            UrlFilterType::TrueIfMatches,
            &origins,
            &domains,
            &outside,
            &NoSuffixes,
        ));
        assert!(does_url_match_filter(
            UrlFilterType::FalseIfMatches,
            &origins,
            &domains,
            &outside,
            &NoSuffixes,
        ));
    }

    #[test]
    fn synchronous_backend_failure_is_reported_once() {
        let stored = Rc::new(RefCell::new(None));
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: stored.clone(),
        })));
        let calls = Rc::new(RefCell::new(0));
        let calls_clone = calls.clone();
        let result = cache.get_backend(Box::new(move |_result| {
            *calls_clone.borrow_mut() += 1;
        }));
        assert_eq!(result.0, TEST_ERR_FAILED);
        assert!(result.1.is_none());
        assert_eq!(*calls.borrow(), 0);
        assert!(cache.get_current_backend().is_none());
    }

    #[test]
    fn pending_backend_creation_runs_the_callback_later() {
        let stored = Rc::new(RefCell::new(None));
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: true,
            stored: stored.clone(),
        })));
        let seen = Rc::new(RefCell::new(None));
        let seen_clone = seen.clone();
        let result = cache.get_backend(Box::new(move |result: GetBackendResult| {
            *seen_clone.borrow_mut() = Some(result.0);
        }));
        assert_eq!(result.0, ERR_IO_PENDING);
        assert!(seen.borrow().is_none());

        let callback = stored.borrow_mut().take();
        if let Some(callback) = callback {
            callback(TestBackendResult {
                net_error: TEST_ERR_FAILED,
                backend: None,
            });
        }
        assert_eq!(*seen.borrow(), Some(TEST_ERR_FAILED));
    }

    #[test]
    fn doom_without_backend_fails_and_transaction_is_created() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let transaction = cache.create_transaction(RequestPriority::Medium);
        assert_eq!(transaction.id(), 1);
        let rv = cache.with(|state| state.doom_entry(b"0/0/https://a.com/", None));
        assert_eq!(rv, TEST_ERR_FAILED);
    }

    #[test]
    fn invalidation_filter_add_and_remove() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let filter = InvalidationFilter {
            begin_time: Time::default(),
            end_time: Time::default(),
            filter_type: UrlFilterType::TrueIfMatches,
            origins: BTreeSet::new(),
            domains: BTreeSet::new(),
            was_loaded_from_disk: false,
        };
        cache.add_invalidation_filter(filter.clone());
        assert_eq!(cache.get_invalidation_filter_count_for_testing(), 1);
        cache.remove_invalidation_filter(&filter);
        assert_eq!(cache.get_invalidation_filter_count_for_testing(), 0);
    }

    /// A disk entry that records its doom and close, for the drop tests.
    struct FakeDiskEntry {
        key: Vec<u8>,
        doomed: Rc<Cell<bool>>,
        closed: Rc<Cell<bool>>,
    }

    impl Entry for FakeDiskEntry {
        fn doom(&mut self) {
            self.doomed.set(true);
        }

        fn close(&mut self) {
            self.closed.set(true);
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
            ERR_FAILED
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
            ERR_FAILED
        }

        fn read_sparse_data(
            &mut self,
            _offset: i64,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_FAILED
        }

        fn write_sparse_data(
            &mut self,
            _offset: i64,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_FAILED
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
            ERR_FAILED
        }

        fn set_last_used_time_for_test(&mut self, _time: Time) {}
    }

    struct DiskFlags {
        doomed: Rc<Cell<bool>>,
        closed: Rc<Cell<bool>>,
    }

    /// Activates a fake entry under `key`, as `ActivateEntry` does.
    fn activate_fake(cache: &HttpCache, key: &[u8]) -> (Rc<ActiveEntry>, DiskFlags) {
        let flags = DiskFlags {
            doomed: Rc::new(Cell::new(false)),
            closed: Rc::new(Cell::new(false)),
        };
        let disk = FakeDiskEntry {
            key: key.to_vec(),
            doomed: flags.doomed.clone(),
            closed: flags.closed.clone(),
        };
        let entry = cache
            .with(|state| state.activate_entry(Box::new(disk), false))
            .ok()
            .expect("the fake entry is not invalidated");
        (entry, flags)
    }

    fn active_count(cache: &HttpCache) -> usize {
        cache.with(|state| state.entries.borrow().active.len())
    }

    fn doomed_count(cache: &HttpCache) -> usize {
        cache.with(|state| state.entries.borrow().doomed.len())
    }

    #[test]
    fn dropping_last_reference_removes_active_entry_at_once() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let (entry, flags) = activate_fake(&cache, b"key-a");
        assert!(cache.with(|state| state.has_active_entry(b"key-a")));
        assert_eq!(active_count(&cache), 1);

        drop(entry);

        assert!(!cache.with(|state| state.has_active_entry(b"key-a")));
        assert_eq!(active_count(&cache), 0);
        assert!(flags.closed.get());
        assert!(!flags.doomed.get());
    }

    #[test]
    fn entry_stays_active_while_another_reference_is_held() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let (entry, flags) = activate_fake(&cache, b"key-b");
        let second = entry.clone();

        drop(entry);
        assert_eq!(active_count(&cache), 1);
        assert!(!flags.closed.get());

        drop(second);
        assert_eq!(active_count(&cache), 0);
        assert!(flags.closed.get());
    }

    #[test]
    fn doomed_entry_leaves_the_doomed_set_when_dropped() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let (entry, flags) = activate_fake(&cache, b"key-c");

        let rv = cache.with(|state| state.doom_entry(b"key-c", None));
        assert_eq!(rv, OK);
        assert!(flags.doomed.get());
        assert_eq!(active_count(&cache), 0);
        assert_eq!(doomed_count(&cache), 1);

        drop(entry);

        assert_eq!(doomed_count(&cache), 0);
        assert_eq!(active_count(&cache), 0);
        assert!(flags.closed.get());
    }

    #[test]
    fn entry_with_empty_key_is_found_by_address() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let (entry, flags) = activate_fake(&cache, b"");
        assert_eq!(active_count(&cache), 1);

        drop(entry);

        assert_eq!(active_count(&cache), 0);
        assert!(flags.closed.get());
    }

    #[test]
    fn drop_while_registry_is_busy_leaves_a_dead_weak_that_lookups_skip() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let (entry, flags) = activate_fake(&cache, b"key-d");
        let registry = cache.with(|state| state.entries.clone());

        let busy = registry.borrow_mut();
        drop(entry);
        // The drop could not reach the maps, so the dead weak pointer stays.
        assert!(flags.closed.get());
        assert_eq!(busy.active.len(), 1);
        drop(busy);

        assert!(!cache.with(|state| state.has_active_entry(b"key-d")));
        assert_eq!(active_count(&cache), 0);
    }

    #[test]
    fn dead_weak_entries_are_pruned_by_the_lookup() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let (entry, _flags) = activate_fake(&cache, b"key-e");
        let weak = Rc::downgrade(&entry);
        drop(entry);
        cache.with(|state| {
            state
                .entries
                .borrow_mut()
                .active
                .insert(b"key-e".to_vec(), weak);
        });
        assert_eq!(active_count(&cache), 1);

        assert!(!cache.with(|state| state.has_active_entry(b"key-e")));
        assert_eq!(active_count(&cache), 0);
    }

    #[test]
    fn teardown_clears_both_maps() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let (live, _live_flags) = activate_fake(&cache, b"key-f");
        let (doomed, _doomed_flags) = activate_fake(&cache, b"key-g");
        cache.with(|state| state.doom_entry(b"key-g", None));
        assert_eq!(active_count(&cache), 1);
        assert_eq!(doomed_count(&cache), 1);

        cache.with(|state| state.teardown());

        assert_eq!(active_count(&cache), 0);
        assert_eq!(doomed_count(&cache), 0);
        // The entries outlive the cache only after it is gone, so their drop
        // does not look for themselves in the cleared maps.
        drop(cache);
        drop(live);
        drop(doomed);
    }

    #[test]
    fn create_then_destroy() {
        // HttpCacheTest::CreateThenDestroy
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        let transaction = cache.create_transaction(RequestPriority::Medium);
        assert_eq!(transaction.id(), 1);
        drop(transaction);
        drop(cache);
    }

    #[test]
    fn split_cache_enabled_by_default() {
        // HttpCacheTest::SplitCacheEnabledByDefault. The feature is disabled by
        // default and nothing overrides it, so the default turns it on.
        clear_globals_for_testing();
        let features = FeatureList::default();
        split_cache_feature_enable_by_default(&features);
        assert!(is_split_cache_enabled(&features));
        clear_globals_for_testing();
    }

    #[test]
    fn split_cache_enabled_by_default_but_overridden() {
        // HttpCacheTest::SplitCacheEnabledByDefaultButOverridden
        clear_globals_for_testing();
        let mut features = FeatureList::default();
        features.set_enabled(&SPLIT_CACHE_BY_NETWORK_ISOLATION_KEY, false);
        // Enabling it here should have no effect as it is already overridden.
        split_cache_feature_enable_by_default(&features);
        assert!(!is_split_cache_enabled(&features));
        clear_globals_for_testing();
    }

    #[test]
    fn split_cache_default_enable_panics_when_a_cache_is_made() {
        // `CHECK(!g_enable_split_cache && !g_init_cache)`.
        clear_globals_for_testing();
        G_INIT_CACHE.with(|g| g.set(true));
        let result = std::panic::catch_unwind(|| {
            split_cache_feature_enable_by_default(&FeatureList::default());
        });
        clear_globals_for_testing();
        assert!(result.is_err());
    }

    #[test]
    fn mode_and_clock_round_trip() {
        let cache = HttpCache::new(test_deps(Box::new(TestBackendFactory {
            pending: false,
            stored: Rc::new(RefCell::new(None)),
        })));
        assert_eq!(cache.mode(), Mode::Normal);
        cache.set_mode(Mode::Disable);
        assert_eq!(cache.mode(), Mode::Disable);
        let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
        cache.set_clock_for_testing(clock.clone());
        assert_eq!(cache.clock().now(), clock.now());
    }
}
