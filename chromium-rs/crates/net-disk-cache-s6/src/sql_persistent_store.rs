// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_persistent_store.h` and `.cc`.
//!
//! This module has the nested types of `disk_cache::SqlPersistentStore`, the
//! free functions of its `.cc` file, and the class [`SqlPersistentStore`]
//! with its members. The shards, the shared cache manager and the task
//! manager are in no crate, so the class takes them as the traits
//! [`BackendShard`], [`SqlSharedCacheManager`] and [`SqlAsyncTaskManager`].
//! The nested types are at module level, so the Rust
//! `SqlPersistentStore::ResId` is [`ResId`], and so on.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeTicks};
use net_base_s3::features::{
    SQL_DISK_CACHE_INCREMENTAL_VACUUM, SQL_DISK_CACHE_LOAD_INDEX_ON_INIT,
    SQL_DISK_CACHE_REDUCE_UMA, SQL_DISK_CACHE_SERIAL_CHECKPOINT, SQL_DISK_CACHE_SERIAL_INITIALIZE,
};
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use net_base_s4::io_buffer::{GrowableIOBuffer, IOBuffer};
use net_disk_cache_s1::sql::sql_shared_cache_blob_handle::SqlSharedCacheBlobHandle;
use net_disk_cache_s2::cache_entry_key::CacheEntryKey;
use net_disk_cache_s2::entry_write_buffer::EntryWriteBuffer;
use net_disk_cache_s2::sql_backend_aliases::{
    CacheEntryKeyHash, MemoryEntryDataHints, SqlPersistentStoreResId, SqlPersistentStoreShardId,
    SqlSharedCacheDbId, SqlSharedCacheResourceId, SqlSharedCacheRowId,
};
use net_disk_cache_s2::sql_backend_constants::{
    SQL_BACKEND_EVICTION_HIGH_WATER_MARK_PERMILLE, SQL_BACKEND_EVICTION_LOW_WATER_MARK_PERMILLE,
    SQL_BACKEND_IDLE_TIME_EVICTION_HIGH_WATER_MARK_PERMILLE,
    SQL_BACKEND_MAX_FILE_RATIO_DENOMINATOR, SQL_BACKEND_MAX_SPARSE_DATA_RATIO_DENOMINATOR,
    SQL_BACKEND_MIN_FILE_SIZE_LIMIT, SQL_BACKEND_STATIC_RESOURCE_SIZE,
    SQL_DISK_CACHE_BACKEND_HISTOGRAM_PREFIX,
};
use net_disk_cache_s3::sql::sql_persistent_store_in_memory_index::SqlPersistentStoreInMemoryIndex;
use net_dns_s2::disk_cache::sql::eviction_candidate_aggregator::{
    EvictionCandidateAggregator, ShardId as EvictionShardIdTrait, ShardTaskRunner,
};
use net_http_s4::disk_cache::RangeResultCallback;
use net_http_s4::http_response_info::HttpResponseInfo;
use url_s2::gurl::GURL;

use crate::sql_shared_cache_handle::SqlSharedCacheHandle;

/// `SqlPersistentStore::ResId`.
pub type ResId = SqlPersistentStoreResId;
/// `SqlPersistentStore::ShardId`.
pub type ShardId = SqlPersistentStoreShardId;

/// `SqlPersistentStore::Error`. The C++ `kMaxValue` is [`Error::MAX_VALUE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Error {
    Ok = 0,
    FailedToCreateDirectory = 1,
    FailedToOpenDatabase = 2,
    FailedToRazeIncompatibleDatabase = 3,
    FailedToStartTransaction = 4,
    FailedToCommitTransaction = 5,
    FailedToInitializeMetaTable = 6,
    FailedToInitializeSchema = 7,
    FailedToSetEntryCountMetadata = 8,
    FailedToSetTotalSizeMetadata = 9,
    FailedToExecute = 10,
    InvalidData = 11,
    AlreadyExists = 12,
    NotFound = 13,
    InvalidArgument = 14,
    BodyEndMismatch = 15,
    FailedForTesting = 16,
    Aborted = 17,
    NotInitialized = 18,
    CheckSumError = 19,
    DatabaseClosed = 20,
    AbortedDueToBrowserActivity = 21,
    FailedToSetAutoVacuum = 22,
    IncrementalVacuumDisabled = 23,
    FailedToInitializeSharedCacheIndexDatabase = 24,
    FailedToSetSharedCacheEnabledMetadata = 25,
    SharedCacheEnabledMismatch = 26,
}

impl Error {
    /// `kMaxValue`: the last error. It is the same value as
    /// [`Error::SharedCacheEnabledMismatch`].
    pub const MAX_VALUE: Error = Error::SharedCacheEnabledMismatch;
}

/// `SqlPersistentStore::EvictionUrgency`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvictionUrgency {
    NotNeeded,
    IdleTime,
    Needed,
}

/// `SqlPersistentStore::IndexState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexState {
    NotReady,
    HashFound,
    HashNotFound,
}

/// `SqlPersistentStore::OpenEntryMode`. It is private in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenEntryMode {
    OpenEntry,
    OpenOrCreateEntry,
}

/// `SqlPersistentStore::SharedCacheEligibleEntry`.
#[derive(Default)]
pub struct SharedCacheEligibleEntry {
    pub key: CacheEntryKey,
    pub url: GURL,
    pub response_info: Option<Box<HttpResponseInfo>>,
    pub nik: NetworkIsolationKey,
}

impl SharedCacheEligibleEntry {
    /// The C++ constructor with arguments.
    pub fn new(
        key: CacheEntryKey,
        url: GURL,
        response_info: Option<Box<HttpResponseInfo>>,
        nik: NetworkIsolationKey,
    ) -> Self {
        Self {
            key,
            url,
            response_info,
            nik,
        }
    }
}

/// `SqlPersistentStore::EntryInfo`. It is move-only in C++, so it is not
/// `Clone` here either.
#[derive(Default)]
pub struct EntryInfo {
    pub res_id: ResId,
    pub last_used: Time,
    pub body_end: i64,
    pub head: Option<Rc<GrowableIOBuffer>>,
    pub shared_cache_resource_id: Option<SqlSharedCacheResourceId>,
    pub shared_cache_handle: Option<Rc<SqlSharedCacheHandle>>,
    pub shared_cache_blob_handle: Option<Rc<dyn SqlSharedCacheBlobHandle>>,
    pub opened: bool,
}

/// `SqlPersistentStore::EntryMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryMetadata {
    pub res_id: ResId,
    pub last_used: Time,
    pub bytes_usage: Option<i64>,
}

impl EntryMetadata {
    pub fn new(res_id: ResId, last_used: Time, bytes_usage: Option<i64>) -> Self {
        Self {
            res_id,
            last_used,
            bytes_usage,
        }
    }
}

/// `SqlPersistentStore::ReadResult`.
#[derive(Clone, Default)]
pub struct ReadResult {
    pub read_bytes: i32,
    pub cache_buffer: Option<Rc<dyn IOBuffer>>,
    pub cache_buffer_offset: i64,
}

/// `SqlPersistentStore::ResIdAndShardId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResIdAndShardId {
    pub res_id: ResId,
    pub shard_id: ShardId,
}

impl ResIdAndShardId {
    pub fn new(res_id: ResId, shard_id: ShardId) -> Self {
        Self { res_id, shard_id }
    }
}

impl Default for ResIdAndShardId {
    /// The C++ default has `res_id` set to `std::numeric_limits<int64_t>::max()`
    /// and `shard_id` set to 0.
    fn default() -> Self {
        Self {
            res_id: SqlPersistentStoreResId(i64::MAX),
            shard_id: SqlPersistentStoreShardId(0),
        }
    }
}

/// `SqlPersistentStore::EntryIterator`: a `base::StrongAlias` of
/// [`ResIdAndShardId`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntryIterator(pub ResIdAndShardId);

impl EntryIterator {
    /// `StrongAlias::value()`.
    pub const fn value(self) -> ResIdAndShardId {
        self.0
    }
}

/// `SqlPersistentStore::EntryInfoWithKeyAndIterator`. It is move-only in C++.
#[derive(Default)]
pub struct EntryInfoWithKeyAndIterator {
    pub info: EntryInfo,
    pub key: CacheEntryKey,
    pub iterator: EntryIterator,
}

/// `SqlPersistentStore::StoreStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoreStatus {
    pub entry_count: i32,
    pub total_size: i64,
}

impl StoreStatus {
    /// The estimated disk usage: the static size of each entry plus the total
    /// size. Each step saturates at `i64::MAX` as the C++ `ClampedNumeric`
    /// does.
    pub fn get_estimated_disk_usage(&self) -> i64 {
        i64::from(self.entry_count)
            .saturating_mul(i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE))
            .saturating_add(self.total_size)
    }
}

/// `SqlPersistentStore::HashAndResId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HashAndResId {
    pub hash: CacheEntryKeyHash,
    pub res_id: ResId,
}

/// `SqlPersistentStore::ResIdList`.
pub type ResIdList = Vec<ResId>;
/// `SqlPersistentStore::HashAndResIdList`.
pub type HashAndResIdList = Vec<HashAndResId>;

/// `SqlPersistentStore::InMemoryIndexAndDoomedResIds`.
pub struct InMemoryIndexAndDoomedResIds {
    pub index: SqlPersistentStoreInMemoryIndex,
    pub doomed_entry_res_ids: ResIdList,
}

impl InMemoryIndexAndDoomedResIds {
    pub fn new(index: SqlPersistentStoreInMemoryIndex, doomed_entry_res_ids: ResIdList) -> Self {
        Self {
            index,
            doomed_entry_res_ids,
        }
    }
}

/// `SqlPersistentStore::EvictionTarget`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvictionTarget {
    pub res_id: ResId,
    pub entry_size_with_overhead: i64,
}

impl EvictionTarget {
    pub fn new(res_id: ResId, entry_size_with_overhead: i64) -> Self {
        Self {
            res_id,
            entry_size_with_overhead,
        }
    }
}

/// `SqlPersistentStore::EvictionTargetQueue`: `base::queue`, a FIFO.
pub type EvictionTargetQueue = VecDeque<EvictionTarget>;

/// `SqlPersistentStore::EvictionResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvictionResult {
    pub error: Error,
    pub evicted_entry_count: usize,
    pub deleted_shared_cache_resources: Vec<SqlSharedCacheResourceId>,
}

impl EvictionResult {
    pub fn new(
        error: Error,
        evicted_entry_count: usize,
        deleted_shared_cache_resources: Vec<SqlSharedCacheResourceId>,
    ) -> Self {
        Self {
            error,
            evicted_entry_count,
            deleted_shared_cache_resources,
        }
    }
}

/// `SqlPersistentStore::EvictionResultWithMetadata`.
pub struct EvictionResultWithMetadata {
    pub result: EvictionResult,
    pub pending_eviction_targets: EvictionTargetQueue,
    pub index: Option<SqlPersistentStoreInMemoryIndex>,
    pub store_status: StoreStatus,
    pub index_mismatch_detected: bool,
}

impl EvictionResultWithMetadata {
    pub fn new(
        result: EvictionResult,
        pending_eviction_targets: EvictionTargetQueue,
        index: Option<SqlPersistentStoreInMemoryIndex>,
        store_status: StoreStatus,
        index_mismatch_detected: bool,
    ) -> Self {
        Self {
            result,
            pending_eviction_targets,
            index,
            store_status,
            index_mismatch_detected,
        }
    }
}

/// `SqlPersistentStore::ResultAndStoreStatus<ResultType>`.
pub struct ResultAndStoreStatus<ResultType> {
    pub result: ResultType,
    pub store_status: StoreStatus,
}

impl<ResultType> ResultAndStoreStatus<ResultType> {
    pub fn new(result: ResultType, store_status: &StoreStatus) -> Self {
        Self {
            result,
            store_status: *store_status,
        }
    }
}

/// `SqlPersistentStore::HashAndSharedCacheResource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HashAndSharedCacheResource {
    pub hash: CacheEntryKeyHash,
    pub shared_cache_resource_id: Option<SqlSharedCacheResourceId>,
}

/// `SqlPersistentStore::UsageAndHash`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsageAndHash {
    pub bytes_usage: i64,
    pub hash: CacheEntryKeyHash,
    pub shared_cache_resource_id: Option<SqlSharedCacheResourceId>,
}

/// `SqlPersistentStore::DeleteLiveEntryResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeleteLiveEntryResult {
    pub deleted_hash_and_res_ids: HashAndResIdList,
    pub deleted_shared_cache_resources: Vec<SqlSharedCacheResourceId>,
}

/// `SqlPersistentStore::InitResult`. It is private in C++.
pub struct InitResult {
    pub max_bytes: Option<i64>,
    pub store_status: StoreStatus,
    pub database_size: i64,
    pub in_memory_data: Option<InMemoryIndexAndDoomedResIds>,
}

impl InitResult {
    pub fn new(
        max_bytes: Option<i64>,
        store_status: &StoreStatus,
        database_size: i64,
        in_memory_data: Option<InMemoryIndexAndDoomedResIds>,
    ) -> Self {
        Self {
            max_bytes,
            store_status: *store_status,
            database_size,
            in_memory_data,
        }
    }
}

/// `SqlPersistentStore::ResIdOrTime`: a `std::variant` of an entry ID and a
/// last-used time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResIdOrTime {
    ResId(ResId),
    Time(Time),
}

/// `base::expected<T, SqlPersistentStore::Error>` and its callbacks.
pub type ErrorCallback = Box<dyn FnOnce(Error)>;
pub type Int32Callback = Box<dyn FnOnce(i32)>;
pub type Int64Callback = Box<dyn FnOnce(i64)>;
pub type BoolCallback = Box<dyn FnOnce(bool)>;
pub type EntryInfoOrError = Result<EntryInfo, Error>;
pub type EntryInfoOrErrorCallback = Box<dyn FnOnce(EntryInfoOrError)>;
pub type OptionalEntryInfoWithKeyAndIterator = Option<EntryInfoWithKeyAndIterator>;
pub type OptionalEntryInfoWithKeyAndIteratorCallback =
    Box<dyn FnOnce(OptionalEntryInfoWithKeyAndIterator)>;
pub type ReadResultOrError = Result<ReadResult, Error>;
pub type ReadResultOrErrorCallback = Box<dyn FnOnce(ReadResultOrError)>;
pub type Int64OrError = Result<i64, Error>;
pub type Int64OrErrorCallback = Box<dyn FnOnce(Int64OrError)>;
pub type EntryMetadataOrError = Result<EntryMetadata, Error>;
pub type EntryMetadataOrErrorCallback = Box<dyn FnOnce(EntryMetadataOrError)>;
pub type HashAndResIdListOrError = Result<HashAndResIdList, Error>;
pub type HashAndResIdListOrErrorCallback = Box<dyn FnOnce(HashAndResIdListOrError)>;
pub type ErrorAndStoreStatus = ResultAndStoreStatus<Error>;
pub type EntryInfoOrErrorAndStoreStatus = ResultAndStoreStatus<EntryInfoOrError>;
pub type EntryMetadataOrErrorAndStoreStatus = ResultAndStoreStatus<EntryMetadataOrError>;
pub type ReadResultOrErrorAndStoreStatus = ResultAndStoreStatus<ReadResultOrError>;
pub type ResIdOrError = Result<ResId, Error>;
pub type ResIdOrErrorCallback = Box<dyn FnOnce(ResIdOrError)>;
pub type ResIdOrErrorAndStoreStatus = ResultAndStoreStatus<ResIdOrError>;
pub type HashAndResIdListOrErrorAndStoreStatus = ResultAndStoreStatus<HashAndResIdListOrError>;
pub type HashAndSharedCacheResourceOrError = Result<HashAndSharedCacheResource, Error>;
pub type HashOrError = Result<CacheEntryKeyHash, Error>;
pub type UsageAndHashOrError = Result<UsageAndHash, Error>;
pub type EvictionResultCallback = Box<dyn FnOnce(EvictionResult)>;
pub type EvictionResultWithMetadataCallback = Box<dyn FnOnce(EvictionResultWithMetadata)>;
pub type DeletedSharedCacheResourceOrError = Result<Option<SqlSharedCacheResourceId>, Error>;
pub type DeletedSharedCacheResourceOrErrorCallback =
    Box<dyn FnOnce(DeletedSharedCacheResourceOrError)>;
pub type DeletedSharedCacheResourcesOrError = Result<Vec<SqlSharedCacheResourceId>, Error>;
pub type DeletedSharedCacheResourcesOrErrorCallback =
    Box<dyn FnOnce(DeletedSharedCacheResourcesOrError)>;
pub type DeleteLiveEntryResultOrError = Result<DeleteLiveEntryResult, Error>;
pub type DeleteLiveEntryResultOrErrorAndStoreStatus =
    ResultAndStoreStatus<DeleteLiveEntryResultOrError>;
pub type DeleteLiveEntryResultOrErrorCallback = Box<dyn FnOnce(DeleteLiveEntryResultOrError)>;
pub type InMemoryIndexAndDoomedResIdsOrError = Result<InMemoryIndexAndDoomedResIds, Error>;
pub type InitResultOrError = Result<InitResult, Error>;
pub type InitResultOrErrorCallback = Box<dyn FnOnce(InitResultOrError)>;

/// The C++ anonymous-namespace function `GroupResIdPerShardId`: the IDs of
/// `excluded_list`, one sorted set of unique IDs for each shard.
///
/// An ID whose shard is not below `size_of_shards` is left out.
pub fn group_res_id_per_shard_id(
    excluded_list: Vec<ResIdAndShardId>,
    size_of_shards: usize,
) -> Vec<BTreeSet<ResId>> {
    let mut res_id_lists: Vec<Vec<ResId>> = vec![Vec::new(); size_of_shards];
    for res_id_and_shard_id in excluded_list {
        if let Some(list) = res_id_lists.get_mut(usize::from(res_id_and_shard_id.shard_id.value()))
        {
            list.push(res_id_and_shard_id.res_id);
        }
    }
    res_id_lists
        .into_iter()
        .map(|list| list.into_iter().collect())
        .collect()
}

/// The C++ anonymous-namespace function `CalculateMaxFileSize`: the largest
/// data of one cache entry, which is `max_bytes / 8`, but at least 5 MiB.
pub fn calculate_max_file_size(max_bytes: i64) -> i64 {
    std::cmp::max(
        max_bytes / i64::from(SQL_BACKEND_MAX_FILE_RATIO_DENOMINATOR),
        SQL_BACKEND_MIN_FILE_SIZE_LIMIT,
    )
}

/// The C++ anonymous-namespace function `AppendResult`: appends `result` to
/// `results` and returns them. It chains the callbacks of a barrier.
pub fn append_result(mut results: Vec<bool>, result: bool) -> Vec<bool> {
    results.push(result);
    results
}

/// The C++ anonymous-namespace function `RecordEvictionHistograms`.
///
/// C++ records to the global UMA system and reads `base::TimeTicks::Now()`.
/// Here the caller passes the histogram sink as `histograms` and the current
/// time as `now`. The durations are recorded in microseconds, as
/// `UmaHistogramMicrosecondsTimes` does.
pub fn record_eviction_histograms(
    histograms: &Histograms,
    method_name: &str,
    error: Error,
    start_time: TimeTicks,
    now: TimeTicks,
    entry_count: usize,
    reduce_uma: bool,
) {
    if reduce_uma {
        return;
    }
    let prefix = SQL_DISK_CACHE_BACKEND_HISTOGRAM_PREFIX;
    let time_suffix = if error == Error::Ok {
        ".SuccessTime"
    } else {
        ".FailureTime"
    };
    histograms.record(
        &format!("{prefix}{method_name}{time_suffix}"),
        (now - start_time).in_micros(),
    );
    histograms.record(&format!("{prefix}{method_name}.Result"), error as i64);
    if error == Error::Ok {
        histograms.record(
            &format!("{prefix}{method_name}.EntryCount"),
            i64::try_from(entry_count).unwrap_or(i64::MAX),
        );
    }
}

// ---------------------------------------------------------------------------
// The class `SqlPersistentStore`.
// ---------------------------------------------------------------------------

/// `SqlPersistentStore::BackendShard`: one database shard. The store calls
/// these methods; the shard is implemented elsewhere (its `.cc` is in no
/// slice). Each method is `&self`, because the C++ store reaches its shards
/// through a const pointer as well, and the shard keeps its own state.
///
/// Callbacks that the C++ passes as `RepeatingCallback` (barriers) are
/// [`RepeatingCallback`]s here, and the others are `Box`ed once-callbacks.
///
/// The store does not post callbacks itself. In C++ a `BackendShard` posts its
/// replies back to the sequence that called it, so the store's callbacks run
/// there. An implementation of this trait does the same: it delivers each
/// callback on the thread of the caller, through a task queue of `chromium_base`
/// if it runs on another thread. The store's callbacks hold `Rc` and are not
/// `Send`, which is why the store cannot post them to another thread itself.
pub trait BackendShard {
    /// `BackendShard::Initialize`.
    fn initialize(&self, user_max_bytes: i64, callback: Box<dyn FnOnce(InitResultOrError)>);
    /// `BackendShard::OpenOrCreateEntry`.
    fn open_or_create_entry(&self, key: &CacheEntryKey, callback: EntryInfoOrErrorCallback);
    /// `BackendShard::OpenEntry`.
    fn open_entry(&self, key: &CacheEntryKey, callback: EntryInfoOrErrorCallback);
    /// `BackendShard::CreateEntry`.
    fn create_entry(
        &self,
        key: &CacheEntryKey,
        creation_time: Time,
        callback: EntryInfoOrErrorCallback,
    );
    /// `BackendShard::DoomEntry`.
    fn doom_entry(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        accept_index_mismatch: bool,
        callback: ErrorCallback,
    );
    /// `BackendShard::DeleteDoomedEntry`.
    fn delete_doomed_entry(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        callback: DeletedSharedCacheResourceOrErrorCallback,
    );
    /// `BackendShard::DeleteLiveEntry`.
    fn delete_live_entry(
        &self,
        key: &CacheEntryKey,
        callback: DeletedSharedCacheResourcesOrErrorCallback,
    );
    /// `BackendShard::DeleteAllEntries`.
    fn delete_all_entries(&self, callback: RepeatingCallback<Error>);
    /// `BackendShard::DeleteLiveEntriesBetween`.
    fn delete_live_entries_between(
        &self,
        initial_time: Time,
        end_time: Time,
        excluded: BTreeSet<ResId>,
        callback: RepeatingCallback<DeletedSharedCacheResourcesOrError>,
    );
    /// `BackendShard::UpdateEntryLastUsedByKey`.
    fn update_entry_last_used_by_key(
        &self,
        key: &CacheEntryKey,
        last_used: Time,
        callback: ErrorCallback,
    );
    /// `BackendShard::WriteEntryDataAndMetadata`.
    #[allow(clippy::too_many_arguments)]
    fn write_entry_data_and_metadata(
        &self,
        key: &CacheEntryKey,
        res_id: Option<ResId>,
        old_body_end: Option<i64>,
        buffer: EntryWriteBuffer,
        last_used: Time,
        new_hints: Option<MemoryEntryDataHints>,
        head_buffer: Option<Rc<dyn IOBuffer>>,
        header_size_delta: i64,
        doomed_new_entry: bool,
        callback: ResIdOrErrorCallback,
    );
    /// `BackendShard::WriteEntryData`.
    #[allow(clippy::too_many_arguments)]
    fn write_entry_data(
        &self,
        key: &CacheEntryKey,
        res_id_or_last_used_time: &ResIdOrTime,
        old_body_end: i64,
        buffer: EntryWriteBuffer,
        truncate: bool,
        doomed_new_entry: bool,
        sparse_write: bool,
        header_size: i64,
        max_sparse_data_size: i64,
        callback: ResIdOrErrorCallback,
    );
    /// `BackendShard::ReadEntryData`.
    #[allow(clippy::too_many_arguments)]
    fn read_entry_data(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        offset: i64,
        buffer: Rc<dyn IOBuffer>,
        buf_len: i32,
        body_end: i64,
        sparse_reading: bool,
        callback: ReadResultOrErrorCallback,
    );
    /// `BackendShard::MoveBlobsToSharedCache`.
    fn move_blobs_to_shared_cache(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        shared_cache_resource_id: SqlSharedCacheResourceId,
        callback: ErrorCallback,
    );
    /// `BackendShard::GetEntryAvailableRange`.
    fn get_entry_available_range(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        offset: i64,
        len: i32,
        callback: RangeResultCallback,
    );
    /// `BackendShard::CalculateSizeOfEntriesBetween`.
    fn calculate_size_of_entries_between(
        &self,
        initial_time: Time,
        end_time: Time,
        callback: RepeatingCallback<Int64OrError>,
    );
    /// `BackendShard::OpenNextEntry`.
    fn open_next_entry(
        &self,
        iterator: &EntryIterator,
        callback: OptionalEntryInfoWithKeyAndIteratorCallback,
    );
    /// `BackendShard::HasPendingEviction`.
    fn has_pending_eviction(&self) -> bool;
    /// `BackendShard::StartEviction`.
    #[allow(clippy::too_many_arguments)]
    fn start_eviction(
        &self,
        size_to_be_removed: i64,
        excluded: BTreeSet<ResId>,
        is_idle_time_eviction: bool,
        aggregator: Arc<EvictionCandidateAggregator<ResId, EvictionShardId>>,
        eviction_abort_flag: Arc<AtomicBool>,
        remaining_mandatory_size: Arc<AtomicI64>,
        callback: RepeatingCallback<EvictionResult>,
    );
    /// `BackendShard::ResumePendingEviction`.
    fn resume_pending_eviction(
        &self,
        excluded: BTreeSet<ResId>,
        is_idle_time_eviction: bool,
        eviction_abort_flag: Arc<AtomicBool>,
        remaining_mandatory_size: Arc<AtomicI64>,
        callback: RepeatingCallback<EvictionResult>,
    );
    /// `BackendShard::GetEntryCount`.
    fn get_entry_count(&self) -> i32;
    /// `BackendShard::GetEntryCountAsync`.
    fn get_entry_count_async(&self, callback: RepeatingCallback<i32>);
    /// `BackendShard::GetSizeOfAllEntries`.
    fn get_size_of_all_entries(&self) -> i64;
    /// `BackendShard::LoadInMemoryIndex`.
    fn load_in_memory_index(&self, callback: RepeatingCallback<Error>);
    /// `BackendShard::MaybeRunCleanupDoomedEntries`. Returns false if the
    /// shard completed synchronously, in which case `callback` is not run.
    fn maybe_run_cleanup_doomed_entries(
        &self,
        callback: DeletedSharedCacheResourcesOrErrorCallback,
    ) -> bool;
    /// `BackendShard::MaybeRunCheckpoint`.
    fn maybe_run_checkpoint(&self, callback: Box<dyn FnOnce(bool)>);
    /// `BackendShard::MaybeRunIncrementalVacuum`.
    fn maybe_run_incremental_vacuum(
        &self,
        abort_flag: Arc<AtomicBool>,
        callback: RepeatingCallback<bool>,
    );
    /// `BackendShard::GetIndexStateForHash`.
    fn get_index_state_for_hash(&self, key_hash: CacheEntryKeyHash) -> IndexState;
    /// `BackendShard::SetInMemoryEntryDataHints`.
    fn set_in_memory_entry_data_hints(
        &self,
        key_hash: CacheEntryKeyHash,
        res_id: ResId,
        hints: MemoryEntryDataHints,
    );
    /// `BackendShard::GetInMemoryEntryDataHints`.
    fn get_in_memory_entry_data_hints(
        &self,
        key_hash: CacheEntryKeyHash,
    ) -> Option<MemoryEntryDataHints>;
    /// `BackendShard::EnableStrictCorruptionCheckForTesting`.
    fn enable_strict_corruption_check_for_testing(&self);
    /// `BackendShard::SetSimulateDbFailureForTesting`.
    fn set_simulate_db_failure_for_testing(&self, fail: bool);
    /// `BackendShard::RazeAndPoisonForTesting`.
    fn raze_and_poison_for_testing(&self);
    /// `BackendShard::SetEvictionHookForTesting`.
    fn set_eviction_hook_for_testing(&self, hook: Rc<dyn Fn()>);
}

/// Gets the handle of a blob, or `None` for an error.
pub type BlobHandleCallback = Box<dyn FnOnce(Option<Rc<dyn SqlSharedCacheBlobHandle>>)>;

/// Gets a shared cache with the access to its blobs, or `None` for a null handle.
pub type CacheHandleCallback =
    Box<dyn FnOnce(Option<(Rc<SqlSharedCacheHandle>, Rc<dyn SharedCacheHandleBlobs>)>)>;

/// `SqlPersistentStore`'s view of the handle of a shared cache. The C++
/// `SqlSharedCacheHandle::operator->` reaches the `SqlSharedCache`, which has
/// `GetBlobHandle`. Here the manager hands out that reach next to the handle.
pub trait SharedCacheHandleBlobs {
    /// `SqlSharedCache::GetBlobHandle`. `callback` gets `None` where the C++
    /// callback gets an error.
    fn get_blob_handle(
        &self,
        key: &CacheEntryKey,
        row_id: SqlSharedCacheRowId,
        body_size: i32,
        callback: BlobHandleCallback,
    );
}

/// `SqlSharedCacheManager`: the shared cache that the store uses when it is
/// enabled.
pub trait SqlSharedCacheManager {
    /// `SqlSharedCacheManager::Init`. `callback` gets whether the index
    /// database opened, which is `base::expected::has_value()` in C++. The
    /// store does not use the error value.
    fn init(&self, callback: Box<dyn FnOnce(bool)>);
    /// `SqlSharedCacheManager::GetCacheByDbId`. `callback` gets `None` where C++
    /// gets a null handle.
    fn get_cache_by_db_id(&self, db_id: SqlSharedCacheDbId, callback: CacheHandleCallback);
    /// `SqlSharedCacheManager::DeleteResources`.
    fn delete_resources(&self, ids: Vec<SqlSharedCacheResourceId>, callback: Box<dyn FnOnce()>);
}

/// `SqlAsyncTaskManager`. The store only passes it to the shards and returns it
/// from `GetAsyncTaskManager()`, and calls none of its methods.
pub trait SqlAsyncTaskManager {}

/// The shard ID as the eviction aggregator uses it: a local type, so that the
/// aggregator's `ShardId` trait can be implemented for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvictionShardId(pub ShardId);

impl EvictionShardIdTrait for EvictionShardId {
    fn value(self) -> usize {
        usize::from(self.0.value())
    }
}

/// `RepeatingCallback<void(T)>`: a callback that can be copied and given to
/// several shards, such as the callbacks of a barrier.
pub type RepeatingCallback<T> = Rc<dyn Fn(T)>;

/// `base::BarrierCallback`: returns a callback that collects `num_callbacks`
/// results, in the order they arrive, and then runs `done` with them once. It
/// runs `done` on the call that brings the count to `num_callbacks`. Further
/// calls are ignored.
///
/// # Panics
///
/// Panics if `num_callbacks` is zero, as `BarrierCallback` does not accept it.
pub fn barrier_callback<T: 'static>(
    num_callbacks: usize,
    done: Box<dyn FnOnce(Vec<T>)>,
) -> RepeatingCallback<T> {
    assert!(
        num_callbacks > 0,
        "a barrier waits for at least one callback"
    );
    struct State<T> {
        results: Vec<T>,
        done: Option<Box<dyn FnOnce(Vec<T>)>>,
    }
    let state = Rc::new(RefCell::new(State {
        results: Vec::with_capacity(num_callbacks),
        done: Some(done),
    }));
    Rc::new(move |value: T| {
        // The borrow ends before `done` runs, so `done` may call back.
        let finished = {
            let mut state = state.borrow_mut();
            state.results.push(value);
            if state.results.len() == num_callbacks {
                state
                    .done
                    .take()
                    .map(|done| (done, std::mem::take(&mut state.results)))
            } else {
                None
            }
        };
        if let Some((done, results)) = finished {
            done(results);
        }
    })
}

/// Runs `callback` only once, through `Box`: a [`RepeatingCallback`] as a
/// once-callback.
fn once_from<T: 'static>(callback: RepeatingCallback<T>) -> Box<dyn FnOnce(T)> {
    Box::new(move |value| callback(value))
}

/// The store. `SqlPersistentStore` in C++ is not copyable, and its callbacks
/// hold a `WeakPtr` to it. Here [`SqlPersistentStore::new`] returns an `Rc`, and
/// the callbacks hold a `Weak`. A callback that finds the store gone does
/// nothing, as a `WeakPtr` does, except where the C++ still runs the callback.
///
/// The shards, the shared cache and the task manager are built by the caller.
/// The C++ constructor builds them from its arguments.
///
/// Methods take `&self`, because the C++ store changes its state through
/// members that are not `const`. Its state lives in `Cell` and `RefCell`
/// fields. No borrow is held while a shard or a callback runs, since a shard
/// can call back into the store.
pub struct SqlPersistentStore {
    weak_self: Weak<SqlPersistentStore>,
    /// The feature values, read at construction. C++ reads the global feature
    /// state at each call.
    features: FeatureList,
    histograms: Histograms,
    clock: Arc<dyn Clock + Send + Sync>,
    background_task_runners: Vec<Arc<dyn ShardTaskRunner>>,
    async_task_manager: Box<dyn SqlAsyncTaskManager>,
    shared_cache_manager: Option<Box<dyn SqlSharedCacheManager>>,
    backend_shards: Vec<Box<dyn BackendShard>>,
    user_max_bytes: i64,
    reduce_uma: bool,
    max_bytes: Cell<i64>,
    high_watermark: Cell<i64>,
    idle_time_high_watermark: Cell<i64>,
    low_watermark: Cell<i64>,
    max_file_size: Cell<i64>,
    eviction_in_progress: Cell<bool>,
    eviction_result_callback: RefCell<Option<ErrorCallback>>,
    in_memory_load_triggered: Cell<bool>,
    in_memory_load_result: Cell<Option<Error>>,
    pending_in_memory_load_result_callbacks: RefCell<Vec<ErrorCallback>>,
}

impl SqlPersistentStore {
    /// `SqlPersistentStore::SqlPersistentStore`.
    ///
    /// `background_task_runners` and `backend_shards` must have one entry for
    /// each shard, in the same order.
    ///
    /// # Panics
    ///
    /// Panics if there are no shards, or if the two lists differ in length.
    /// The C++ store has no shard to route an entry to in that case.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        features: FeatureList,
        histograms: Histograms,
        clock: Arc<dyn Clock + Send + Sync>,
        max_bytes: i64,
        background_task_runners: Vec<Arc<dyn ShardTaskRunner>>,
        backend_shards: Vec<Box<dyn BackendShard>>,
        shared_cache_manager: Option<Box<dyn SqlSharedCacheManager>>,
        async_task_manager: Box<dyn SqlAsyncTaskManager>,
    ) -> Rc<Self> {
        assert!(
            !backend_shards.is_empty(),
            "the store needs at least one shard"
        );
        assert_eq!(background_task_runners.len(), backend_shards.len());
        let reduce_uma = SQL_DISK_CACHE_REDUCE_UMA.get(&features);
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            features,
            histograms,
            clock,
            background_task_runners,
            async_task_manager,
            shared_cache_manager,
            backend_shards,
            user_max_bytes: max_bytes,
            reduce_uma,
            max_bytes: Cell::new(0),
            high_watermark: Cell::new(0),
            idle_time_high_watermark: Cell::new(0),
            low_watermark: Cell::new(0),
            max_file_size: Cell::new(0),
            eviction_in_progress: Cell::new(false),
            eviction_result_callback: RefCell::new(None),
            in_memory_load_triggered: Cell::new(false),
            in_memory_load_result: Cell::new(None),
            pending_in_memory_load_result_callbacks: RefCell::new(Vec::new()),
        })
    }

    /// `SqlPersistentStore::CreateBackendShards`. The C++ builds one
    /// `BackendShard` for each background task runner. The constructor of
    /// `BackendShard` is not ported, so `make_shard` builds shard `index` with
    /// the arguments that the C++ passes.
    ///
    /// # Panics
    ///
    /// Panics if there are 255 or more shards (`CHECK` in C++, where the shard
    /// ID is a `uint8_t`).
    pub fn create_backend_shards(
        num_shards: usize,
        mut make_shard: impl FnMut(ShardId) -> Box<dyn BackendShard>,
    ) -> Vec<Box<dyn BackendShard>> {
        assert!(
            num_shards < usize::from(u8::MAX),
            "CHECK(num_shards < max of ShardId)"
        );
        (0..num_shards)
            .map(|index| {
                let shard_id = SqlPersistentStoreShardId(u8::try_from(index).unwrap_or(u8::MAX));
                make_shard(shard_id)
            })
            .collect()
    }

    fn weak(&self) -> Weak<Self> {
        self.weak_self.clone()
    }

    fn get_size_of_shards(&self) -> usize {
        self.background_task_runners.len()
    }

    /// The shard at `index`. Only the caller computes `index`, and always
    /// below the number of shards.
    fn shard_at(&self, index: usize) -> &dyn BackendShard {
        match self.backend_shards.get(index) {
            Some(shard) => shard.as_ref(),
            None => unreachable!("a shard index is below the number of shards"),
        }
    }

    /// `GetShard(hash)`.
    fn get_shard(&self, hash: CacheEntryKeyHash) -> &dyn BackendShard {
        self.shard_at(usize::from(self.get_shard_id_for_hash(hash).value()))
    }

    /// `GetShard(key)`.
    fn get_shard_for_key(&self, key: &CacheEntryKey) -> &dyn BackendShard {
        self.get_shard(key.hash())
    }

    /// `SqlPersistentStore::Initialize`.
    pub fn initialize(&self, callback: ErrorCallback) {
        // One task for the backend shards, plus one for the shared cache.
        let num_init_tasks = 1 + usize::from(self.shared_cache_manager.is_some());
        let barrier = self.create_barrier_error_callback(callback, num_init_tasks);
        if SQL_DISK_CACHE_SERIAL_INITIALIZE.get(&self.features) {
            let results = Vec::with_capacity(self.get_size_of_shards());
            self.initialize_next_shard(once_from(barrier.clone()), results);
        } else {
            let weak = self.weak();
            let barrier_for_done = barrier.clone();
            let shard_barrier = barrier_callback::<InitResultOrError>(
                self.get_size_of_shards(),
                Box::new(move |results| {
                    if let Some(store) = weak.upgrade() {
                        store.on_initialize_finished(once_from(barrier_for_done), results);
                    }
                }),
            );
            for shard in &self.backend_shards {
                shard.initialize(self.user_max_bytes, once_from(shard_barrier.clone()));
            }
        }
        if let Some(manager) = &self.shared_cache_manager {
            let barrier = barrier.clone();
            manager.init(Box::new(move |ok| {
                barrier(if ok {
                    Error::Ok
                } else {
                    Error::FailedToInitializeSharedCacheIndexDatabase
                });
            }));
        }
    }

    /// `SqlPersistentStore::InitializeNextShard`.
    fn initialize_next_shard(&self, callback: ErrorCallback, results: Vec<InitResultOrError>) {
        if results.len() == self.get_size_of_shards() {
            self.on_initialize_finished(callback, results);
            return;
        }
        let shard_index = results.len();
        let weak = self.weak();
        self.shard_at(shard_index).initialize(
            self.user_max_bytes,
            Box::new(move |result| {
                if let Some(store) = weak.upgrade() {
                    store.on_shard_initialized(callback, results, result);
                }
            }),
        );
    }

    /// `SqlPersistentStore::OnShardInitialized`.
    fn on_shard_initialized(
        &self,
        callback: ErrorCallback,
        mut results: Vec<InitResultOrError>,
        result: InitResultOrError,
    ) {
        if let Err(error) = result {
            callback(error);
            return;
        }
        results.push(result);
        self.initialize_next_shard(callback, results);
    }

    /// `SqlPersistentStore::OnInitializeFinished`.
    fn on_initialize_finished(&self, callback: ErrorCallback, results: Vec<InitResultOrError>) {
        assert_eq!(results.len(), self.get_size_of_shards());
        for result in &results {
            if let Err(error) = result {
                callback(*error);
                return;
            }
        }
        if SQL_DISK_CACHE_LOAD_INDEX_ON_INIT.get(&self.features) {
            self.in_memory_load_result.set(Some(Error::Ok));
        }
        let mut total_database_size: i64 = 0;
        for result in &results {
            let Ok(result) = result else {
                continue;
            };
            // Only the result from shard 0 has max_bytes.
            if let Some(max_bytes) = result.max_bytes {
                self.set_max_size(max_bytes);
                self.histograms.record(
                    &format!("{SQL_DISK_CACHE_BACKEND_HISTOGRAM_PREFIX}MaxSize"),
                    max_bytes / 1024 / 1024,
                );
            }
            total_database_size = total_database_size.saturating_add(result.database_size);
        }
        self.histograms.record(
            &format!("{SQL_DISK_CACHE_BACKEND_HISTOGRAM_PREFIX}DatabaseSize"),
            total_database_size / 1024 / 1024,
        );
        self.histograms.record(
            &format!("{SQL_DISK_CACHE_BACKEND_HISTOGRAM_PREFIX}EntryCount"),
            i64::from(self.get_entry_count()),
        );
        self.histograms.record(
            &format!("{SQL_DISK_CACHE_BACKEND_HISTOGRAM_PREFIX}TotalSize"),
            self.get_size_of_all_entries() / 1024 / 1024,
        );
        callback(Error::Ok);
    }

    /// `SqlPersistentStore::OpenOrCreateEntry`.
    pub fn open_or_create_entry(&self, key: &CacheEntryKey, callback: EntryInfoOrErrorCallback) {
        let weak = self.weak();
        let key_for_callback = key.clone();
        self.get_shard_for_key(key).open_or_create_entry(
            key,
            Box::new(move |result| {
                if let Some(store) = weak.upgrade() {
                    store.on_open_entry_finished(
                        key_for_callback,
                        OpenEntryMode::OpenOrCreateEntry,
                        callback,
                        result,
                    );
                }
            }),
        );
    }

    /// `SqlPersistentStore::OpenEntry`.
    pub fn open_entry(&self, key: &CacheEntryKey, callback: EntryInfoOrErrorCallback) {
        let weak = self.weak();
        let key_for_callback = key.clone();
        self.get_shard_for_key(key).open_entry(
            key,
            Box::new(move |result| {
                if let Some(store) = weak.upgrade() {
                    store.on_open_entry_finished(
                        key_for_callback,
                        OpenEntryMode::OpenEntry,
                        callback,
                        result,
                    );
                }
            }),
        );
    }

    /// `SqlPersistentStore::OnOpenEntryFinished`.
    fn on_open_entry_finished(
        &self,
        key: CacheEntryKey,
        mode: OpenEntryMode,
        callback: EntryInfoOrErrorCallback,
        result: EntryInfoOrError,
    ) {
        let mut entry_info = match result {
            Ok(entry_info) => entry_info,
            Err(error) => {
                callback(Err(error));
                return;
            }
        };
        // An entry that does not use the shared cache is returned at once.
        let Some(resource_id) = entry_info.shared_cache_resource_id else {
            callback(Ok(entry_info));
            return;
        };
        let Some(manager) = self.shared_cache_manager.as_deref() else {
            unreachable!("CHECK(shared_cache_manager_): an entry with a shared cache resource needs the shared cache");
        };
        let row_id = resource_id.row_id;
        let body_size = i32::try_from(
            entry_info
                .body_end
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)),
        )
        .unwrap_or(i32::MAX);
        let weak = self.weak();
        // Asynchronously fetch the shared cache handle for the database ID.
        manager.get_cache_by_db_id(
            resource_id.db_id,
            Box::new(move |found| {
                let Some(store) = weak.upgrade() else {
                    return;
                };
                let Some((handle, blobs)) = found.filter(|(handle, _)| handle.is_valid()) else {
                    store.on_shared_cache_fetch_failed(&key, mode, callback);
                    return;
                };
                entry_info.shared_cache_handle = Some(handle);
                // Asynchronously fetch the blob handle for the row ID.
                let weak = store.weak();
                let key_for_blob = key.clone();
                blobs.get_blob_handle(
                    &key,
                    row_id,
                    body_size,
                    Box::new(move |blob_handle| {
                        let Some(store) = weak.upgrade() else {
                            return;
                        };
                        let Some(blob_handle) = blob_handle else {
                            store.on_shared_cache_fetch_failed(&key_for_blob, mode, callback);
                            return;
                        };
                        entry_info.shared_cache_blob_handle = Some(blob_handle);
                        callback(Ok(entry_info));
                    }),
                );
            }),
        );
    }

    /// `SqlPersistentStore::OnSharedCacheFetchFailed`.
    fn on_shared_cache_fetch_failed(
        &self,
        key: &CacheEntryKey,
        mode: OpenEntryMode,
        callback: EntryInfoOrErrorCallback,
    ) {
        // The handle or the blob handle could not be fetched. Delete the live
        // entry from its shard, which has become invalid.
        let weak = self.weak();
        let key_for_store = key.clone();
        self.delete_live_entry(
            key,
            Box::new(move |_error| {
                let Some(store) = weak.upgrade() else {
                    return;
                };
                match mode {
                    // The invalid entry is gone, so create a new one for `key`.
                    OpenEntryMode::OpenOrCreateEntry => {
                        store.create_entry(&key_for_store, store.clock.now(), callback);
                    }
                    OpenEntryMode::OpenEntry => callback(Err(Error::NotFound)),
                }
            }),
        );
    }

    /// `SqlPersistentStore::CreateEntry`.
    pub fn create_entry(
        &self,
        key: &CacheEntryKey,
        creation_time: Time,
        callback: EntryInfoOrErrorCallback,
    ) {
        self.get_shard_for_key(key)
            .create_entry(key, creation_time, callback);
    }

    /// `SqlPersistentStore::DoomEntry`.
    pub fn doom_entry(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        accept_index_mismatch: bool,
        callback: ErrorCallback,
    ) {
        self.get_shard_for_key(key)
            .doom_entry(key, res_id, accept_index_mismatch, callback);
    }

    /// `SqlPersistentStore::DeleteDoomedEntry`.
    pub fn delete_doomed_entry(&self, key: &CacheEntryKey, res_id: ResId, callback: ErrorCallback) {
        self.get_shard_for_key(key).delete_doomed_entry(
            key,
            res_id,
            self.wrap_callback_with_single_shared_cache_delete(callback),
        );
    }

    /// `SqlPersistentStore::DeleteLiveEntry`.
    pub fn delete_live_entry(&self, key: &CacheEntryKey, callback: ErrorCallback) {
        self.get_shard_for_key(key)
            .delete_live_entry(key, self.wrap_callback_with_shared_cache_delete(callback));
    }

    /// `SqlPersistentStore::DeleteAllEntries`.
    pub fn delete_all_entries(&self, callback: ErrorCallback) {
        let barrier = self.create_barrier_error_callback(callback, 0);
        for shard in &self.backend_shards {
            shard.delete_all_entries(barrier.clone());
        }
    }

    /// `SqlPersistentStore::DeleteLiveEntriesBetween`.
    pub fn delete_live_entries_between(
        &self,
        initial_time: Time,
        end_time: Time,
        excluded_list: Vec<ResIdAndShardId>,
        callback: ErrorCallback,
    ) {
        let weak = self.weak();
        let barrier = barrier_callback::<DeletedSharedCacheResourcesOrError>(
            self.get_size_of_shards(),
            Box::new(move |results| {
                let mut first_error = Error::Ok;
                let mut all_deleted_resources = Vec::new();
                for result in results {
                    match result {
                        Ok(deleted) => all_deleted_resources.extend(deleted),
                        Err(error) if first_error == Error::Ok => first_error = error,
                        Err(_) => {}
                    }
                }
                if let Some(store) = weak.upgrade() {
                    if !all_deleted_resources.is_empty() {
                        store.on_shared_cache_resources_deleted(all_deleted_resources);
                    }
                }
                callback(first_error);
            }),
        );
        let res_id_sets = group_res_id_per_shard_id(excluded_list, self.get_size_of_shards());
        for (shard, res_id_set) in self.backend_shards.iter().zip(res_id_sets) {
            shard.delete_live_entries_between(
                initial_time,
                end_time,
                res_id_set.into_iter().collect(),
                barrier.clone(),
            );
        }
    }

    /// `SqlPersistentStore::UpdateEntryLastUsedByKey`.
    pub fn update_entry_last_used_by_key(
        &self,
        key: &CacheEntryKey,
        last_used: Time,
        callback: ErrorCallback,
    ) {
        self.get_shard_for_key(key)
            .update_entry_last_used_by_key(key, last_used, callback);
    }

    /// `SqlPersistentStore::WriteEntryDataAndMetadata`.
    #[allow(clippy::too_many_arguments)]
    pub fn write_entry_data_and_metadata(
        &self,
        key: &CacheEntryKey,
        res_id: Option<ResId>,
        old_body_end: Option<i64>,
        buffer: EntryWriteBuffer,
        last_used: Time,
        new_hints: Option<MemoryEntryDataHints>,
        head_buffer: Option<Rc<dyn IOBuffer>>,
        header_size_delta: i64,
        doomed_new_entry: bool,
        callback: ResIdOrErrorCallback,
    ) {
        self.get_shard_for_key(key).write_entry_data_and_metadata(
            key,
            res_id,
            old_body_end,
            buffer,
            last_used,
            new_hints,
            head_buffer,
            header_size_delta,
            doomed_new_entry,
            callback,
        );
    }

    /// `SqlPersistentStore::WriteEntryData`.
    #[allow(clippy::too_many_arguments)]
    pub fn write_entry_data(
        &self,
        key: &CacheEntryKey,
        res_id_or_last_used_time: &ResIdOrTime,
        old_body_end: i64,
        buffer: EntryWriteBuffer,
        truncate: bool,
        doomed_new_entry: bool,
        sparse_write: bool,
        header_size: i64,
        callback: ResIdOrErrorCallback,
    ) {
        let max_sparse_data_size =
            self.max_bytes.get() / i64::from(SQL_BACKEND_MAX_SPARSE_DATA_RATIO_DENOMINATOR);
        self.get_shard_for_key(key).write_entry_data(
            key,
            res_id_or_last_used_time,
            old_body_end,
            buffer,
            truncate,
            doomed_new_entry,
            sparse_write,
            header_size,
            max_sparse_data_size,
            callback,
        );
    }

    /// `SqlPersistentStore::ReadEntryData`.
    #[allow(clippy::too_many_arguments)]
    pub fn read_entry_data(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        offset: i64,
        buffer: Rc<dyn IOBuffer>,
        buf_len: i32,
        body_end: i64,
        sparse_reading: bool,
        callback: ReadResultOrErrorCallback,
    ) {
        self.get_shard_for_key(key).read_entry_data(
            key,
            res_id,
            offset,
            buffer,
            buf_len,
            body_end,
            sparse_reading,
            callback,
        );
    }

    /// `SqlPersistentStore::MoveBlobsToSharedCache`.
    pub fn move_blobs_to_shared_cache(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        shared_cache_resource_id: SqlSharedCacheResourceId,
        callback: ErrorCallback,
    ) {
        self.get_shard_for_key(key).move_blobs_to_shared_cache(
            key,
            res_id,
            shared_cache_resource_id,
            callback,
        );
    }

    /// `SqlPersistentStore::GetEntryAvailableRange`.
    pub fn get_entry_available_range(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        offset: i64,
        len: i32,
        callback: RangeResultCallback,
    ) {
        self.get_shard_for_key(key)
            .get_entry_available_range(key, res_id, offset, len, callback);
    }

    /// `SqlPersistentStore::CalculateSizeOfEntriesBetween`. The sizes are added
    /// with saturation.
    pub fn calculate_size_of_entries_between(
        &self,
        initial_time: Time,
        end_time: Time,
        callback: Int64OrErrorCallback,
    ) {
        let barrier = barrier_callback::<Int64OrError>(
            self.get_size_of_shards(),
            Box::new(move |results| {
                let mut total_size: i64 = 0;
                for result in results {
                    match result {
                        Ok(size) => total_size = total_size.saturating_add(size),
                        Err(error) => {
                            callback(Err(error));
                            return;
                        }
                    }
                }
                callback(Ok(total_size));
            }),
        );
        for shard in &self.backend_shards {
            shard.calculate_size_of_entries_between(initial_time, end_time, barrier.clone());
        }
    }

    /// `SqlPersistentStore::OpenNextEntry`.
    pub fn open_next_entry(
        &self,
        iterator: &EntryIterator,
        callback: OptionalEntryInfoWithKeyAndIteratorCallback,
    ) {
        let shard_id = iterator.value().shard_id;
        if usize::from(shard_id.value()) >= self.get_size_of_shards() {
            callback(None);
            return;
        }
        let weak = self.weak();
        self.shard_at(usize::from(shard_id.value()))
            .open_next_entry(
                iterator,
                Box::new(move |result| {
                    let Some(store) = weak.upgrade() else {
                        return;
                    };
                    if result.is_some() {
                        callback(result);
                        return;
                    }
                    // Continue with the next shard, from its first entry.
                    let next = EntryIterator(ResIdAndShardId {
                        res_id: ResIdAndShardId::default().res_id,
                        shard_id: SqlPersistentStoreShardId(shard_id.value().wrapping_add(1)),
                    });
                    store.open_next_entry(&next, callback);
                }),
            );
    }

    /// `SqlPersistentStore::GetEvictionUrgency`.
    pub fn get_eviction_urgency(&self) -> EvictionUrgency {
        if self.eviction_in_progress.get() {
            return EvictionUrgency::NotNeeded;
        }
        if self.has_pending_eviction() {
            return EvictionUrgency::Needed;
        }
        // The total size is compared with each high watermark in turn.
        let current_size = self.get_size_of_all_entries();
        if current_size > self.high_watermark.get() {
            return EvictionUrgency::Needed;
        }
        if current_size > self.idle_time_high_watermark.get() {
            return EvictionUrgency::IdleTime;
        }
        EvictionUrgency::NotNeeded
    }

    /// `SqlPersistentStore::StartEviction`.
    ///
    /// # Panics
    ///
    /// Panics if an eviction is already in progress (`CHECK` in C++).
    pub fn start_eviction(
        &self,
        excluded_list: Vec<ResIdAndShardId>,
        is_idle_time_eviction: bool,
        eviction_abort_flag: Arc<AtomicBool>,
        callback: ErrorCallback,
    ) {
        assert!(
            !self.eviction_in_progress.get(),
            "CHECK(!eviction_in_progress_)"
        );
        self.eviction_in_progress.set(true);
        let weak = self.weak();
        let new_callback: ErrorCallback = Box::new(move |result| {
            if let Some(store) = weak.upgrade() {
                store.eviction_in_progress.set(false);
            }
            callback(result);
        });
        let weak = self.weak();
        self.maybe_load_in_memory_index(Box::new(move |load_index_result| {
            if let Some(store) = weak.upgrade() {
                store.start_eviction_internal(
                    excluded_list,
                    is_idle_time_eviction,
                    eviction_abort_flag,
                    new_callback,
                    load_index_result,
                );
            }
        }));
    }

    /// `SqlPersistentStore::StartEvictionInternal`.
    fn start_eviction_internal(
        &self,
        excluded_list: Vec<ResIdAndShardId>,
        is_idle_time_eviction: bool,
        eviction_abort_flag: Arc<AtomicBool>,
        callback: ErrorCallback,
        load_index_result: Error,
    ) {
        if load_index_result != Error::Ok {
            callback(load_index_result);
            return;
        }
        let excluded_res_id_sets =
            group_res_id_per_shard_id(excluded_list, self.get_size_of_shards());
        if self.has_pending_eviction() {
            self.resume_pending_eviction(
                excluded_res_id_sets,
                is_idle_time_eviction,
                eviction_abort_flag,
                callback,
            );
        } else {
            self.start_new_eviction(
                excluded_res_id_sets,
                is_idle_time_eviction,
                eviction_abort_flag,
                callback,
            );
        }
    }

    /// `SqlPersistentStore::ResumePendingEviction`.
    fn resume_pending_eviction(
        &self,
        excluded_res_id_sets: Vec<BTreeSet<ResId>>,
        is_idle_time_eviction: bool,
        eviction_abort_flag: Arc<AtomicBool>,
        callback: ErrorCallback,
    ) {
        let size_of_all_entries = self.get_size_of_all_entries();
        // The size is below the high watermark and the abort flag is set: there
        // is nothing to do, so no task is posted to a shard.
        if size_of_all_entries <= self.high_watermark.get()
            && eviction_abort_flag.load(Ordering::Relaxed)
        {
            callback(Error::Ok);
            return;
        }
        let remaining_mandatory_size = Arc::new(AtomicI64::new(
            (size_of_all_entries - self.high_watermark.get()).max(0),
        ));
        let weak = self.weak();
        let finished_sets = excluded_res_id_sets.clone();
        let abort_flag = eviction_abort_flag.clone();
        let start_time = self.clock.now_ticks();
        let barrier = barrier_callback::<EvictionResult>(
            self.get_size_of_shards(),
            Box::new(move |results| {
                if let Some(store) = weak.upgrade() {
                    store.on_pending_eviction_finished(
                        finished_sets,
                        is_idle_time_eviction,
                        abort_flag,
                        start_time,
                        callback,
                        results,
                    );
                }
            }),
        );
        for (shard, excluded) in self.backend_shards.iter().zip(excluded_res_id_sets) {
            shard.resume_pending_eviction(
                excluded.into_iter().collect(),
                is_idle_time_eviction,
                eviction_abort_flag.clone(),
                remaining_mandatory_size.clone(),
                barrier.clone(),
            );
        }
    }

    /// `SqlPersistentStore::OnPendingEvictionFinished`.
    fn on_pending_eviction_finished(
        &self,
        excluded_res_id_sets: Vec<BTreeSet<ResId>>,
        is_idle_time_eviction: bool,
        eviction_abort_flag: Arc<AtomicBool>,
        start_time: TimeTicks,
        callback: ErrorCallback,
        results: Vec<EvictionResult>,
    ) {
        let (error, count, all_deleted_resources) = Self::aggregate_eviction_results(results);
        if !all_deleted_resources.is_empty() {
            self.on_shared_cache_resources_deleted(all_deleted_resources);
        }
        record_eviction_histograms(
            &self.histograms,
            if is_idle_time_eviction {
                "ResumeEvictionOnIdleTime"
            } else {
                "ResumeEviction"
            },
            error,
            start_time,
            self.clock.now_ticks(),
            count,
            self.reduce_uma,
        );
        if error != Error::Ok || self.has_pending_eviction() {
            callback(error);
            return;
        }
        self.start_new_eviction(
            excluded_res_id_sets,
            is_idle_time_eviction,
            eviction_abort_flag,
            callback,
        );
    }

    /// The part of `OnPendingEvictionFinished` and `OnEvictionFinished` that
    /// is common to both: the last error, the sum of the evicted entries, and
    /// the shared cache resources that were deleted.
    fn aggregate_eviction_results(
        results: Vec<EvictionResult>,
    ) -> (Error, usize, Vec<SqlSharedCacheResourceId>) {
        let mut error = Error::Ok;
        let mut count: usize = 0;
        let mut all_deleted_resources = Vec::new();
        for result in results {
            if result.error != Error::Ok {
                error = result.error;
            }
            count = count.saturating_add(result.evicted_entry_count);
            all_deleted_resources.extend(result.deleted_shared_cache_resources);
        }
        (error, count, all_deleted_resources)
    }

    /// `SqlPersistentStore::StartNewEviction`.
    ///
    /// # Panics
    ///
    /// Panics if a new eviction's callback is already set, or if the size to
    /// remove is not positive (both `CHECK`s in C++).
    fn start_new_eviction(
        &self,
        excluded_res_id_sets: Vec<BTreeSet<ResId>>,
        is_idle_time_eviction: bool,
        eviction_abort_flag: Arc<AtomicBool>,
        callback: ErrorCallback,
    ) {
        assert!(
            self.eviction_result_callback.borrow().is_none(),
            "CHECK(!eviction_result_callback_)"
        );
        let size_of_all_entries = self.get_size_of_all_entries();
        let threshold = if is_idle_time_eviction {
            self.idle_time_high_watermark.get()
        } else {
            self.high_watermark.get()
        };
        if size_of_all_entries <= threshold {
            callback(Error::Ok);
            return;
        }
        let size_to_be_removed = size_of_all_entries - self.low_watermark.get();
        assert!(size_to_be_removed > 0, "CHECK(size_to_be_removed > 0)");
        let remaining_mandatory_size = Arc::new(AtomicI64::new(
            (size_of_all_entries - self.high_watermark.get()).max(0),
        ));
        *self.eviction_result_callback.borrow_mut() = Some(callback);
        let weak = self.weak();
        let start_time = self.clock.now_ticks();
        let barrier = barrier_callback::<EvictionResult>(
            self.get_size_of_shards(),
            Box::new(move |results| {
                if let Some(store) = weak.upgrade() {
                    store.on_eviction_finished(is_idle_time_eviction, start_time, results);
                }
            }),
        );
        let aggregator = Arc::new(EvictionCandidateAggregator::new(
            size_to_be_removed,
            self.background_task_runners.clone(),
            self.clock.clone(),
        ));
        for (shard, excluded) in self.backend_shards.iter().zip(excluded_res_id_sets) {
            shard.start_eviction(
                size_to_be_removed,
                excluded.into_iter().collect(),
                is_idle_time_eviction,
                aggregator.clone(),
                eviction_abort_flag.clone(),
                remaining_mandatory_size.clone(),
                barrier.clone(),
            );
        }
    }

    /// `SqlPersistentStore::OnEvictionFinished`.
    fn on_eviction_finished(
        &self,
        is_idle_time_eviction: bool,
        start_time: TimeTicks,
        results: Vec<EvictionResult>,
    ) {
        let (error, count, all_deleted_resources) = Self::aggregate_eviction_results(results);
        if !all_deleted_resources.is_empty() {
            self.on_shared_cache_resources_deleted(all_deleted_resources);
        }
        record_eviction_histograms(
            &self.histograms,
            if is_idle_time_eviction {
                "RunNewEvictionOnIdleTime"
            } else {
                "RunNewEviction"
            },
            error,
            start_time,
            self.clock.now_ticks(),
            count,
            self.reduce_uma,
        );
        let callback = self.eviction_result_callback.borrow_mut().take();
        let Some(callback) = callback else {
            unreachable!(
                "CHECK(eviction_result_callback_): an eviction that finished has a callback"
            );
        };
        callback(error);
    }

    /// `SqlPersistentStore::HasPendingEviction`.
    pub fn has_pending_eviction(&self) -> bool {
        self.backend_shards
            .iter()
            .any(|shard| shard.has_pending_eviction())
    }

    /// `SqlPersistentStore::MaxFileSize`.
    pub fn max_file_size(&self) -> i64 {
        self.max_file_size.get()
    }

    /// `SqlPersistentStore::MaxSize`.
    pub fn max_size(&self) -> i64 {
        self.max_bytes.get()
    }

    /// `SqlPersistentStore::GetEntryCount`. The sum saturates at the limits of
    /// `int32_t`, as `base::ClampedNumeric` does.
    pub fn get_entry_count(&self) -> i32 {
        self.backend_shards.iter().fold(0_i32, |total, shard| {
            total.saturating_add(shard.get_entry_count())
        })
    }

    /// `SqlPersistentStore::GetEntryCountAsync`. The sum saturates.
    pub fn get_entry_count_async(&self, callback: Int32Callback) {
        let barrier = barrier_callback::<i32>(
            self.get_size_of_shards(),
            Box::new(move |results| {
                let total = results.into_iter().fold(0_i32, i32::saturating_add);
                callback(total);
            }),
        );
        for shard in &self.backend_shards {
            shard.get_entry_count_async(barrier.clone());
        }
    }

    /// `SqlPersistentStore::GetSizeOfAllEntries`. The sum saturates, as
    /// `base::ClampedNumeric` does.
    pub fn get_size_of_all_entries(&self) -> i64 {
        self.backend_shards.iter().fold(0_i64, |total, shard| {
            total.saturating_add(shard.get_size_of_all_entries())
        })
    }

    /// `SqlPersistentStore::MaybeLoadInMemoryIndex`.
    pub fn maybe_load_in_memory_index(&self, callback: ErrorCallback) {
        if let Some(result) = self.in_memory_load_result.get() {
            callback(result);
            return;
        }
        self.pending_in_memory_load_result_callbacks
            .borrow_mut()
            .push(callback);
        if self.in_memory_load_triggered.get() {
            return;
        }
        self.in_memory_load_triggered.set(true);
        let weak = self.weak();
        let barrier = self.create_barrier_error_callback(
            Box::new(move |result| {
                if let Some(store) = weak.upgrade() {
                    store.on_load_in_memory_index_finished(result);
                }
            }),
            0,
        );
        for shard in &self.backend_shards {
            shard.load_in_memory_index(barrier.clone());
        }
    }

    /// `SqlPersistentStore::OnLoadInMemoryIndexFinished`.
    fn on_load_in_memory_index_finished(&self, result: Error) {
        assert!(
            self.in_memory_load_result.get().is_none(),
            "CHECK(!in_memory_load_result_)"
        );
        self.in_memory_load_result.set(Some(result));
        let callbacks =
            std::mem::take(&mut *self.pending_in_memory_load_result_callbacks.borrow_mut());
        for callback in callbacks {
            callback(result);
        }
    }

    /// `SqlPersistentStore::MaybeRunCleanupDoomedEntries`.
    pub fn maybe_run_cleanup_doomed_entries(&self, callback: ErrorCallback) -> bool {
        let barrier = self.create_barrier_error_callback(callback, 0);
        let mut sync_return_count = 0_usize;
        for shard in &self.backend_shards {
            let barrier = barrier.clone();
            let wrapped =
                self.wrap_callback_with_shared_cache_delete(Box::new(move |error| barrier(error)));
            if !shard.maybe_run_cleanup_doomed_entries(wrapped) {
                // The shard completed synchronously, so it returned false.
                sync_return_count += 1;
            }
        }
        if sync_return_count == self.get_size_of_shards() {
            // No shard scheduled a cleanup task.
            return false;
        }
        for _ in 0..sync_return_count {
            barrier(Error::Ok);
        }
        // At least one shard scheduled a task.
        true
    }

    /// `SqlPersistentStore::MaybeRunCheckpoint`.
    pub fn maybe_run_checkpoint(&self, callback: Box<dyn FnOnce(bool)>) {
        if SQL_DISK_CACHE_SERIAL_CHECKPOINT.get(&self.features) {
            let results = Vec::with_capacity(self.backend_shards.len());
            self.run_next_checkpoint(callback, results);
            return;
        }
        let barrier = barrier_callback::<bool>(
            self.get_size_of_shards(),
            Box::new(move |results| callback(results.into_iter().any(|ran| ran))),
        );
        for shard in &self.backend_shards {
            shard.maybe_run_checkpoint(once_from(barrier.clone()));
        }
    }

    /// `SqlPersistentStore::RunNextCheckpoint`.
    fn run_next_checkpoint(&self, callback: Box<dyn FnOnce(bool)>, results: Vec<bool>) {
        if results.len() == self.backend_shards.len() {
            callback(results.into_iter().any(|ran| ran));
            return;
        }
        let index = results.len();
        let weak = self.weak();
        self.shard_at(index)
            .maybe_run_checkpoint(Box::new(move |ran| {
                let results = append_result(results, ran);
                if let Some(store) = weak.upgrade() {
                    store.run_next_checkpoint(callback, results);
                }
            }));
    }

    /// `SqlPersistentStore::MaybeRunIncrementalVacuum`.
    pub fn maybe_run_incremental_vacuum(
        &self,
        abort_flag: Arc<AtomicBool>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        if !SQL_DISK_CACHE_INCREMENTAL_VACUUM.get(&self.features) {
            callback(false);
            return;
        }
        let barrier = barrier_callback::<bool>(
            self.get_size_of_shards(),
            Box::new(move |results| callback(results.into_iter().all(|ran| ran))),
        );
        for shard in &self.backend_shards {
            shard.maybe_run_incremental_vacuum(abort_flag.clone(), barrier.clone());
        }
    }

    /// `SqlPersistentStore::OnSharedCacheResourcesDeleted`.
    pub fn on_shared_cache_resources_deleted(&self, ids: Vec<SqlSharedCacheResourceId>) {
        if ids.is_empty() {
            return;
        }
        if let Some(manager) = &self.shared_cache_manager {
            manager.delete_resources(ids, Box::new(|| {}));
        }
    }

    /// `SqlPersistentStore::WrapCallbackWithSingleSharedCacheDelete`.
    fn wrap_callback_with_single_shared_cache_delete(
        &self,
        callback: ErrorCallback,
    ) -> DeletedSharedCacheResourceOrErrorCallback {
        let weak = self.weak();
        Box::new(move |result: DeletedSharedCacheResourceOrError| {
            if let Ok(Some(id)) = &result {
                if let Some(store) = weak.upgrade() {
                    store.on_shared_cache_resources_deleted(vec![*id]);
                }
            }
            callback(result.err().unwrap_or(Error::Ok));
        })
    }

    /// `SqlPersistentStore::WrapCallbackWithSharedCacheDelete`.
    fn wrap_callback_with_shared_cache_delete(
        &self,
        callback: ErrorCallback,
    ) -> DeletedSharedCacheResourcesOrErrorCallback {
        let weak = self.weak();
        Box::new(move |result: DeletedSharedCacheResourcesOrError| {
            if let Ok(deleted) = &result {
                if !deleted.is_empty() {
                    if let Some(store) = weak.upgrade() {
                        store.on_shared_cache_resources_deleted(deleted.clone());
                    }
                }
            }
            callback(result.err().unwrap_or(Error::Ok));
        })
    }

    /// `SqlPersistentStore::EnableStrictCorruptionCheckForTesting`.
    pub fn enable_strict_corruption_check_for_testing(&self) {
        for shard in &self.backend_shards {
            shard.enable_strict_corruption_check_for_testing();
        }
    }

    /// `SqlPersistentStore::SetSimulateDbFailureForTesting`.
    pub fn set_simulate_db_failure_for_testing(&self, fail: bool) {
        for shard in &self.backend_shards {
            shard.set_simulate_db_failure_for_testing(fail);
        }
    }

    /// `SqlPersistentStore::SetSimulateDbShardFailureForTesting`.
    ///
    /// # Panics
    ///
    /// Panics if `shard_index` is not a shard (`CHECK_LT` in C++).
    pub fn set_simulate_db_shard_failure_for_testing(&self, shard_index: usize, fail: bool) {
        assert!(
            shard_index < self.backend_shards.len(),
            "CHECK_LT(shard_index, size)"
        );
        self.shard_at(shard_index)
            .set_simulate_db_failure_for_testing(fail);
    }

    /// `SqlPersistentStore::RazeAndPoisonForTesting`.
    pub fn raze_and_poison_for_testing(&self) {
        for shard in &self.backend_shards {
            shard.raze_and_poison_for_testing();
        }
    }

    /// `SqlPersistentStore::SetEvictionHookForTesting`.
    pub fn set_eviction_hook_for_testing(&self, hook: Rc<dyn Fn()>) {
        for shard in &self.backend_shards {
            shard.set_eviction_hook_for_testing(hook.clone());
        }
    }

    /// `SqlPersistentStore::GetIndexStateForHash`.
    pub fn get_index_state_for_hash(&self, key_hash: CacheEntryKeyHash) -> IndexState {
        self.get_shard(key_hash).get_index_state_for_hash(key_hash)
    }

    /// `SqlPersistentStore::SetInMemoryEntryDataHints`.
    pub fn set_in_memory_entry_data_hints(
        &self,
        key_hash: CacheEntryKeyHash,
        res_id: ResId,
        hints: MemoryEntryDataHints,
    ) {
        self.get_shard(key_hash)
            .set_in_memory_entry_data_hints(key_hash, res_id, hints);
    }

    /// `SqlPersistentStore::GetInMemoryEntryDataHints`.
    pub fn get_in_memory_entry_data_hints(
        &self,
        key_hash: CacheEntryKeyHash,
    ) -> Option<MemoryEntryDataHints> {
        self.get_shard(key_hash)
            .get_in_memory_entry_data_hints(key_hash)
    }

    /// `SqlPersistentStore::GetShardIdForHash`.
    pub fn get_shard_id_for_hash(&self, key_hash: CacheEntryKeyHash) -> ShardId {
        // `int32_t % size_t` in C++ converts the hash to `size_t` first, so a
        // negative hash is sign-extended and the remainder is taken as unsigned.
        let shards = u64::try_from(self.get_size_of_shards()).unwrap_or(u64::MAX);
        let index = (i64::from(key_hash.value()) as u64) % shards;
        SqlPersistentStoreShardId(u8::try_from(index).unwrap_or(u8::MAX))
    }

    /// `SqlPersistentStore::SetMaxSize`. The watermarks are computed with
    /// saturation.
    pub fn set_max_size(&self, max_bytes: i64) {
        let permille = |per_mille: i32| max_bytes.saturating_mul(i64::from(per_mille)) / 1000;
        self.max_bytes.set(max_bytes);
        self.high_watermark
            .set(permille(SQL_BACKEND_EVICTION_HIGH_WATER_MARK_PERMILLE));
        self.idle_time_high_watermark.set(permille(
            SQL_BACKEND_IDLE_TIME_EVICTION_HIGH_WATER_MARK_PERMILLE,
        ));
        self.low_watermark
            .set(permille(SQL_BACKEND_EVICTION_LOW_WATER_MARK_PERMILLE));
        self.max_file_size.set(calculate_max_file_size(max_bytes));
    }

    /// `SqlPersistentStore::GetAsyncTaskManager`.
    pub fn get_async_task_manager(&self) -> &dyn SqlAsyncTaskManager {
        self.async_task_manager.as_ref()
    }

    /// `SqlPersistentStore::GetSharedCacheManager`.
    pub fn get_shared_cache_manager(&self) -> Option<&dyn SqlSharedCacheManager> {
        self.shared_cache_manager.as_deref()
    }

    /// `SqlPersistentStore::shared_cache_manager_for_testing`.
    pub fn shared_cache_manager_for_testing(&self) -> Option<&dyn SqlSharedCacheManager> {
        self.shared_cache_manager.as_deref()
    }

    /// `SqlPersistentStore::GetShardForTesting(ShardId)`. Returns `None` for
    /// an index that is not a shard; C++ has no such check.
    pub fn get_shard_for_testing(&self, shard_id: ShardId) -> Option<&dyn BackendShard> {
        self.backend_shards
            .get(usize::from(shard_id.value()))
            .map(|shard| shard.as_ref())
    }

    /// `SqlPersistentStore::GetShardForTesting(CacheEntryKey::Hash)`: the
    /// overload that takes a hash, under its own name.
    pub fn get_shard_for_testing_by_hash(&self, hash: CacheEntryKeyHash) -> &dyn BackendShard {
        self.get_shard(hash)
    }

    /// `SqlPersistentStore::CreateBarrierErrorCallback`. Runs `callback` with the
    /// first error that arrives, or `Ok` when all the tasks succeed.
    fn create_barrier_error_callback(
        &self,
        callback: ErrorCallback,
        num_tasks: usize,
    ) -> RepeatingCallback<Error> {
        let num_tasks = if num_tasks == 0 {
            self.get_size_of_shards()
        } else {
            num_tasks
        };
        barrier_callback::<Error>(
            num_tasks,
            Box::new(move |errors| {
                callback(
                    errors
                        .into_iter()
                        .find(|error| *error != Error::Ok)
                        .unwrap_or(Error::Ok),
                );
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use net_disk_cache_s2::sql_backend_aliases::{
        SqlPersistentStoreResId, SqlPersistentStoreShardId,
    };

    fn ids(values: &[(i64, u8)]) -> Vec<ResIdAndShardId> {
        values
            .iter()
            .map(|&(res_id, shard_id)| {
                ResIdAndShardId::new(
                    SqlPersistentStoreResId(res_id),
                    SqlPersistentStoreShardId(shard_id),
                )
            })
            .collect()
    }

    #[test]
    fn error_max_value_is_last_error() {
        assert_eq!(Error::SharedCacheEnabledMismatch, Error::MAX_VALUE);
        assert_eq!(26, Error::MAX_VALUE as i32);
        assert_eq!(0, Error::Ok as i32);
    }

    #[test]
    fn res_id_and_shard_id_default_is_sentinel() {
        let default = ResIdAndShardId::default();
        assert_eq!(SqlPersistentStoreResId(i64::MAX), default.res_id);
        assert_eq!(SqlPersistentStoreShardId(0), default.shard_id);
        assert_eq!(default, EntryIterator::default().value());
    }

    #[test]
    fn estimated_disk_usage_adds_static_size_per_entry() {
        let status = StoreStatus {
            entry_count: 3,
            total_size: 1000,
        };
        assert_eq!(3 * 300 + 1000, status.get_estimated_disk_usage());
        assert_eq!(0, StoreStatus::default().get_estimated_disk_usage());
    }

    #[test]
    fn estimated_disk_usage_saturates() {
        let status = StoreStatus {
            entry_count: i32::MAX,
            total_size: i64::MAX,
        };
        assert_eq!(i64::MAX, status.get_estimated_disk_usage());
    }

    #[test]
    fn group_res_id_per_shard_id_sorts_and_removes_duplicates() {
        let groups = group_res_id_per_shard_id(ids(&[(5, 1), (2, 0), (3, 1), (5, 1)]), 3);
        assert_eq!(3, groups.len());
        assert_eq!(
            vec![SqlPersistentStoreResId(2)],
            groups[0].iter().copied().collect::<Vec<_>>()
        );
        assert_eq!(
            vec![SqlPersistentStoreResId(3), SqlPersistentStoreResId(5)],
            groups[1].iter().copied().collect::<Vec<_>>()
        );
        assert!(groups[2].is_empty());
    }

    #[test]
    fn group_res_id_per_shard_id_ignores_out_of_range_shards() {
        let groups = group_res_id_per_shard_id(ids(&[(7, 9)]), 2);
        assert_eq!(2, groups.len());
        assert!(groups.iter().all(|set| set.is_empty()));
    }

    #[test]
    fn max_file_size_is_an_eighth_with_a_floor() {
        assert_eq!(SQL_BACKEND_MIN_FILE_SIZE_LIMIT, calculate_max_file_size(0));
        assert_eq!(
            SQL_BACKEND_MIN_FILE_SIZE_LIMIT,
            calculate_max_file_size(8 * SQL_BACKEND_MIN_FILE_SIZE_LIMIT - 8)
        );
        assert_eq!(
            800 * 1024 * 1024,
            calculate_max_file_size(6400 * 1024 * 1024)
        );
    }

    #[test]
    fn append_result_keeps_order() {
        let results = append_result(append_result(Vec::new(), true), false);
        assert_eq!(vec![true, false], results);
    }

    #[test]
    fn eviction_target_equality_compares_both_fields() {
        assert_eq!(
            EvictionTarget::new(SqlPersistentStoreResId(1), 2),
            EvictionTarget::new(SqlPersistentStoreResId(1), 2)
        );
        assert_ne!(
            EvictionTarget::new(SqlPersistentStoreResId(1), 2),
            EvictionTarget::new(SqlPersistentStoreResId(1), 3)
        );
    }

    #[test]
    fn histograms_are_skipped_when_uma_is_reduced() {
        let histograms = Histograms::default();
        let start = TimeTicks::default();
        record_eviction_histograms(
            &histograms,
            "Evict",
            Error::Ok,
            start,
            start + TimeDelta::from_micros(5),
            2,
            true,
        );
        assert_eq!(0, histograms.total("Net.SqlDiskCache.Backend.Evict.Result"));
    }

    #[test]
    fn success_records_time_result_and_entry_count() {
        let histograms = Histograms::default();
        let start = TimeTicks::default();
        record_eviction_histograms(
            &histograms,
            "Evict",
            Error::Ok,
            start,
            start + TimeDelta::from_micros(5),
            2,
            false,
        );
        assert_eq!(
            vec![5],
            histograms.samples("Net.SqlDiskCache.Backend.Evict.SuccessTime")
        );
        assert_eq!(
            vec![Error::Ok as i64],
            histograms.samples("Net.SqlDiskCache.Backend.Evict.Result")
        );
        assert_eq!(
            vec![2],
            histograms.samples("Net.SqlDiskCache.Backend.Evict.EntryCount")
        );
    }

    #[test]
    fn failure_records_failure_time_and_no_entry_count() {
        let histograms = Histograms::default();
        let start = TimeTicks::default();
        record_eviction_histograms(
            &histograms,
            "Evict",
            Error::FailedToExecute,
            start,
            start + TimeDelta::from_micros(7),
            2,
            false,
        );
        assert_eq!(
            vec![7],
            histograms.samples("Net.SqlDiskCache.Backend.Evict.FailureTime")
        );
        assert_eq!(
            vec![Error::FailedToExecute as i64],
            histograms.samples("Net.SqlDiskCache.Backend.Evict.Result")
        );
        assert_eq!(
            0,
            histograms.total("Net.SqlDiskCache.Backend.Evict.EntryCount")
        );
    }
}

/// Tests of the store's own logic, with a fake shard. The C++ tests of the
/// store run a real database, and are not ported here (see lib.rs).
#[cfg(test)]
mod store_tests {
    use super::*;
    use std::cell::Cell;

    /// A clock that is always at the same time.
    struct FixedClock;

    impl Clock for FixedClock {
        fn now(&self) -> Time {
            Time::default()
        }
        fn now_ticks(&self) -> TimeTicks {
            TimeTicks::default()
        }
    }

    /// A task runner that runs each task at once, on the current thread.
    struct InlineRunner;

    impl ShardTaskRunner for InlineRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            true
        }
        fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
            task();
        }
    }

    /// A shard whose answers are set by the test. The methods that the store
    /// tests do not reach do nothing.
    #[derive(Default)]
    struct FakeShard {
        entry_count: i32,
        size: i64,
        /// The max bytes that shard 0 reports, or `None`.
        init_max_bytes: Option<i64>,
        /// The error that the shard reports, or `None` for success.
        init_error: Option<Error>,
        delete_all_error: Option<Error>,
        has_next_entry: bool,
        checkpoint_result: bool,
    }

    impl BackendShard for FakeShard {
        fn initialize(&self, _user_max_bytes: i64, callback: Box<dyn FnOnce(InitResultOrError)>) {
            let result = match self.init_error {
                Some(error) => Err(error),
                None => Ok(InitResult::new(
                    self.init_max_bytes,
                    &StoreStatus::default(),
                    0,
                    None,
                )),
            };
            callback(result);
        }
        fn open_or_create_entry(&self, _key: &CacheEntryKey, _callback: EntryInfoOrErrorCallback) {}
        fn open_entry(&self, _key: &CacheEntryKey, _callback: EntryInfoOrErrorCallback) {}
        fn create_entry(
            &self,
            _key: &CacheEntryKey,
            _creation_time: Time,
            _callback: EntryInfoOrErrorCallback,
        ) {
        }
        fn doom_entry(
            &self,
            _key: &CacheEntryKey,
            _res_id: ResId,
            _accept: bool,
            _callback: ErrorCallback,
        ) {
        }
        fn delete_doomed_entry(
            &self,
            _key: &CacheEntryKey,
            _res_id: ResId,
            _callback: DeletedSharedCacheResourceOrErrorCallback,
        ) {
        }
        fn delete_live_entry(
            &self,
            _key: &CacheEntryKey,
            _callback: DeletedSharedCacheResourcesOrErrorCallback,
        ) {
        }
        fn delete_all_entries(&self, callback: RepeatingCallback<Error>) {
            callback(self.delete_all_error.unwrap_or(Error::Ok));
        }
        fn delete_live_entries_between(
            &self,
            _i: Time,
            _e: Time,
            _x: BTreeSet<ResId>,
            _callback: RepeatingCallback<DeletedSharedCacheResourcesOrError>,
        ) {
        }
        fn update_entry_last_used_by_key(
            &self,
            _key: &CacheEntryKey,
            _last_used: Time,
            _callback: ErrorCallback,
        ) {
        }
        fn write_entry_data_and_metadata(
            &self,
            _key: &CacheEntryKey,
            _res_id: Option<ResId>,
            _old_body_end: Option<i64>,
            _buffer: EntryWriteBuffer,
            _last_used: Time,
            _new_hints: Option<MemoryEntryDataHints>,
            _head_buffer: Option<Rc<dyn IOBuffer>>,
            _header_size_delta: i64,
            _doomed_new_entry: bool,
            _callback: ResIdOrErrorCallback,
        ) {
        }
        fn write_entry_data(
            &self,
            _key: &CacheEntryKey,
            _res_id_or_last_used_time: &ResIdOrTime,
            _old_body_end: i64,
            _buffer: EntryWriteBuffer,
            _truncate: bool,
            _doomed_new_entry: bool,
            _sparse_write: bool,
            _header_size: i64,
            _max_sparse_data_size: i64,
            _callback: ResIdOrErrorCallback,
        ) {
        }
        fn read_entry_data(
            &self,
            _key: &CacheEntryKey,
            _res_id: ResId,
            _offset: i64,
            _buffer: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _body_end: i64,
            _sparse_reading: bool,
            _callback: ReadResultOrErrorCallback,
        ) {
        }
        fn move_blobs_to_shared_cache(
            &self,
            _key: &CacheEntryKey,
            _res_id: ResId,
            _id: SqlSharedCacheResourceId,
            _callback: ErrorCallback,
        ) {
        }
        fn get_entry_available_range(
            &self,
            _key: &CacheEntryKey,
            _res_id: ResId,
            _offset: i64,
            _len: i32,
            _callback: RangeResultCallback,
        ) {
        }
        fn calculate_size_of_entries_between(
            &self,
            _i: Time,
            _e: Time,
            callback: RepeatingCallback<Int64OrError>,
        ) {
            callback(Ok(self.size));
        }
        fn open_next_entry(
            &self,
            _iterator: &EntryIterator,
            callback: OptionalEntryInfoWithKeyAndIteratorCallback,
        ) {
            callback(
                self.has_next_entry
                    .then(EntryInfoWithKeyAndIterator::default),
            );
        }
        fn has_pending_eviction(&self) -> bool {
            false
        }
        fn start_eviction(
            &self,
            _size: i64,
            _excluded: BTreeSet<ResId>,
            _idle: bool,
            _aggregator: Arc<EvictionCandidateAggregator<ResId, EvictionShardId>>,
            _abort: Arc<AtomicBool>,
            _remaining: Arc<AtomicI64>,
            _callback: RepeatingCallback<EvictionResult>,
        ) {
        }
        fn resume_pending_eviction(
            &self,
            _excluded: BTreeSet<ResId>,
            _idle: bool,
            _abort: Arc<AtomicBool>,
            _remaining: Arc<AtomicI64>,
            _callback: RepeatingCallback<EvictionResult>,
        ) {
        }
        fn get_entry_count(&self) -> i32 {
            self.entry_count
        }
        fn get_entry_count_async(&self, callback: RepeatingCallback<i32>) {
            callback(self.entry_count);
        }
        fn get_size_of_all_entries(&self) -> i64 {
            self.size
        }
        fn load_in_memory_index(&self, callback: RepeatingCallback<Error>) {
            callback(Error::Ok);
        }
        fn maybe_run_cleanup_doomed_entries(
            &self,
            _callback: DeletedSharedCacheResourcesOrErrorCallback,
        ) -> bool {
            false
        }
        fn maybe_run_checkpoint(&self, callback: Box<dyn FnOnce(bool)>) {
            callback(self.checkpoint_result);
        }
        fn maybe_run_incremental_vacuum(
            &self,
            _abort: Arc<AtomicBool>,
            _callback: RepeatingCallback<bool>,
        ) {
        }
        fn get_index_state_for_hash(&self, _key_hash: CacheEntryKeyHash) -> IndexState {
            IndexState::NotReady
        }
        fn set_in_memory_entry_data_hints(
            &self,
            _key_hash: CacheEntryKeyHash,
            _res_id: ResId,
            _hints: MemoryEntryDataHints,
        ) {
        }
        fn get_in_memory_entry_data_hints(
            &self,
            _key_hash: CacheEntryKeyHash,
        ) -> Option<MemoryEntryDataHints> {
            None
        }
        fn enable_strict_corruption_check_for_testing(&self) {}
        fn set_simulate_db_failure_for_testing(&self, _fail: bool) {}
        fn raze_and_poison_for_testing(&self) {}
        fn set_eviction_hook_for_testing(&self, _hook: Rc<dyn Fn()>) {}
    }

    struct NoTaskManager;
    impl SqlAsyncTaskManager for NoTaskManager {}

    /// Builds a store with one fake shard per element of `shards`.
    fn store_with(shards: Vec<FakeShard>, max_bytes: i64) -> Rc<SqlPersistentStore> {
        let runners: Vec<Arc<dyn ShardTaskRunner>> = shards
            .iter()
            .map(|_| Arc::new(InlineRunner) as Arc<dyn ShardTaskRunner>)
            .collect();
        let boxed: Vec<Box<dyn BackendShard>> = shards
            .into_iter()
            .map(|shard| Box::new(shard) as Box<dyn BackendShard>)
            .collect();
        SqlPersistentStore::new(
            FeatureList::default(),
            Histograms::default(),
            Arc::new(FixedClock),
            max_bytes,
            runners,
            boxed,
            None,
            Box::new(NoTaskManager),
        )
    }

    #[test]
    fn barrier_callback_runs_done_once_with_results_in_arrival_order() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_in_done = seen.clone();
        let barrier = barrier_callback::<i32>(
            3,
            Box::new(move |results| seen_in_done.borrow_mut().push(results)),
        );
        barrier(30);
        barrier(10);
        assert!(seen.borrow().is_empty());
        barrier(20);
        // A call after the last one is ignored.
        barrier(99);
        assert_eq!(*seen.borrow(), vec![vec![30, 10, 20]]);
    }

    #[test]
    fn delete_all_entries_reports_first_error_in_arrival_order() {
        let shards = vec![
            FakeShard {
                delete_all_error: Some(Error::Ok),
                ..Default::default()
            },
            FakeShard {
                delete_all_error: Some(Error::FailedToExecute),
                ..Default::default()
            },
            FakeShard {
                delete_all_error: Some(Error::NotFound),
                ..Default::default()
            },
        ];
        let store = store_with(shards, 1000);
        let result = Rc::new(Cell::new(None));
        let result_in_callback = result.clone();
        store.delete_all_entries(Box::new(move |error| result_in_callback.set(Some(error))));
        assert_eq!(result.get(), Some(Error::FailedToExecute));
    }

    #[test]
    fn entry_count_and_size_saturate() {
        let store = store_with(
            vec![
                FakeShard {
                    entry_count: i32::MAX,
                    size: i64::MAX,
                    ..Default::default()
                },
                FakeShard {
                    entry_count: 5,
                    size: 7,
                    ..Default::default()
                },
            ],
            1000,
        );
        assert_eq!(store.get_entry_count(), i32::MAX);
        assert_eq!(store.get_size_of_all_entries(), i64::MAX);
    }

    #[test]
    fn set_max_size_sets_the_watermarks_and_the_urgency() {
        // 1000 bytes: the high watermark is 950, the idle one 925, and the
        // low one 900. The maximum file size is at least 5 MiB.
        let store = store_with(
            vec![FakeShard {
                size: 951,
                ..Default::default()
            }],
            1000,
        );
        store.set_max_size(1000);
        assert_eq!(store.max_size(), 1000);
        assert_eq!(store.max_file_size(), SQL_BACKEND_MIN_FILE_SIZE_LIMIT);
        assert_eq!(store.get_eviction_urgency(), EvictionUrgency::Needed);

        let store = store_with(
            vec![FakeShard {
                size: 926,
                ..Default::default()
            }],
            1000,
        );
        store.set_max_size(1000);
        assert_eq!(store.get_eviction_urgency(), EvictionUrgency::IdleTime);

        let store = store_with(
            vec![FakeShard {
                size: 925,
                ..Default::default()
            }],
            1000,
        );
        store.set_max_size(1000);
        assert_eq!(store.get_eviction_urgency(), EvictionUrgency::NotNeeded);
    }

    #[test]
    fn max_file_size_is_a_ratio_of_large_caches() {
        // 800 MiB divided by 8 is 100 MiB, which is above the 5 MiB minimum.
        let store = store_with(vec![FakeShard::default()], 0);
        store.set_max_size(800 * 1024 * 1024);
        assert_eq!(store.max_file_size(), 100 * 1024 * 1024);
    }

    #[test]
    fn shard_for_hash_is_the_remainder_of_the_sign_extended_hash() {
        let store = store_with(
            vec![
                FakeShard::default(),
                FakeShard::default(),
                FakeShard::default(),
            ],
            1000,
        );
        // 2^64 - 1 is divisible by 3, 5 is 2 mod 3, and 2^64 - 2 is 2 mod 3.
        assert_eq!(
            store.get_shard_id_for_hash(CacheEntryKeyHash(-1)),
            SqlPersistentStoreShardId(0)
        );
        assert_eq!(
            store.get_shard_id_for_hash(CacheEntryKeyHash(5)),
            SqlPersistentStoreShardId(2)
        );
        assert_eq!(
            store.get_shard_id_for_hash(CacheEntryKeyHash(-2)),
            SqlPersistentStoreShardId(2)
        );
    }

    #[test]
    fn open_next_entry_moves_to_the_next_shard_when_one_is_empty() {
        let store = store_with(
            vec![
                FakeShard::default(),
                FakeShard {
                    has_next_entry: true,
                    ..Default::default()
                },
            ],
            1000,
        );
        let found = Rc::new(Cell::new(None));
        let found_in_callback = found.clone();
        store.open_next_entry(
            &EntryIterator::default(),
            Box::new(move |result| found_in_callback.set(Some(result.is_some()))),
        );
        assert_eq!(found.get(), Some(true));

        // An iterator on a shard that does not exist gives no entry.
        let found = Rc::new(Cell::new(None));
        let found_in_callback = found.clone();
        let past_end = EntryIterator(ResIdAndShardId {
            res_id: SqlPersistentStoreResId(0),
            shard_id: SqlPersistentStoreShardId(2),
        });
        store.open_next_entry(
            &past_end,
            Box::new(move |result| found_in_callback.set(Some(result.is_some()))),
        );
        assert_eq!(found.get(), Some(false));
    }

    #[test]
    fn initialize_takes_max_size_from_shard_zero_and_reports_the_first_error() {
        let store = store_with(
            vec![
                FakeShard {
                    init_max_bytes: Some(1000),
                    ..Default::default()
                },
                FakeShard::default(),
            ],
            0,
        );
        let result = Rc::new(Cell::new(None));
        let result_in_callback = result.clone();
        store.initialize(Box::new(move |error| result_in_callback.set(Some(error))));
        assert_eq!(result.get(), Some(Error::Ok));
        assert_eq!(store.max_size(), 1000);

        let store = store_with(
            vec![
                FakeShard {
                    init_max_bytes: Some(1000),
                    ..Default::default()
                },
                FakeShard {
                    init_error: Some(Error::InvalidData),
                    ..Default::default()
                },
            ],
            0,
        );
        let result = Rc::new(Cell::new(None));
        let result_in_callback = result.clone();
        store.initialize(Box::new(move |error| result_in_callback.set(Some(error))));
        assert_eq!(result.get(), Some(Error::InvalidData));
    }

    #[test]
    fn checkpoint_reports_whether_any_shard_ran_one() {
        let store = store_with(
            vec![
                FakeShard {
                    checkpoint_result: false,
                    ..Default::default()
                },
                FakeShard {
                    checkpoint_result: true,
                    ..Default::default()
                },
                FakeShard {
                    checkpoint_result: false,
                    ..Default::default()
                },
            ],
            1000,
        );
        let ran = Rc::new(Cell::new(None));
        let ran_in_callback = ran.clone();
        store.maybe_run_checkpoint(Box::new(move |result| ran_in_callback.set(Some(result))));
        assert_eq!(ran.get(), Some(true));
    }

    #[test]
    fn eviction_with_nothing_above_the_watermark_completes_with_ok() {
        let store = store_with(
            vec![FakeShard {
                size: 10,
                ..Default::default()
            }],
            1000,
        );
        store.set_max_size(1000);
        let result = Rc::new(Cell::new(None));
        let result_in_callback = result.clone();
        store.start_eviction(
            Vec::new(),
            false,
            Arc::new(AtomicBool::new(false)),
            Box::new(move |error| result_in_callback.set(Some(error))),
        );
        assert_eq!(result.get(), Some(Error::Ok));
        assert_eq!(store.get_eviction_urgency(), EvictionUrgency::NotNeeded);
    }

    #[test]
    fn create_backend_shards_numbers_the_shards_in_order() {
        let mut next = 0_u8;
        let shards = SqlPersistentStore::create_backend_shards(3, |id| {
            assert_eq!(id, SqlPersistentStoreShardId(next));
            next += 1;
            Box::new(FakeShard::default())
        });
        assert_eq!(shards.len(), 3);
        assert_eq!(next, 3);
    }
}

#[cfg(test)]
#[path = "sql_persistent_store_unittest.rs"]
mod sql_persistent_store_unittest;
