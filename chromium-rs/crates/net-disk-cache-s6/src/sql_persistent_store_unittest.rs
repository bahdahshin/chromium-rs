// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the tests of `net/disk_cache/sql/sql_persistent_store_unittest.cc`.
//!
//! This module is a child of `sql_persistent_store`, so that the tests can
//! reach the members that the C++ tests call, such as `MaybeLoadInMemoryIndex`.
//!
//! The C++ fixture runs the store on a real SQLite file. Here the shards are
//! [`MemoryShard`]s: they keep the entries in memory and answer the store's
//! calls as `BackendShard` does. The [`MemoryDb`] behind them is shared with
//! the test, so a second store can open what the first one wrote, as the C++
//! tests reopen the database file.
//!
//! The tests are in the order of the C++ file, with the C++ names. A test that
//! checks files, SQLite rows or metadata written by SQL is not here (see
//! lib.rs).

use super::*;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s3::features::{
    DISK_CACHE_BACKEND_EXPERIMENT, SQL_DISK_CACHE_INCREMENTAL_VACUUM,
    SQL_DISK_CACHE_INCREMENTAL_VACUUM_PAGE_COUNT, SQL_DISK_CACHE_LOAD_INDEX_ON_INIT,
};
use net_base_s4::io_buffer::{
    FillOnceIOBuffer, GrowableIOBuffer, IOBuffer, IOBufferWithSize, StringIOBuffer,
};
use net_disk_cache_s2::cache_entry_key::CacheEntryKey;
use net_disk_cache_s2::entry_write_buffer::EntryWriteBuffer;
use net_disk_cache_s2::sql_backend_aliases::CacheEntryKeyHash;
use net_disk_cache_s2::sql_backend_constants::{
    SQL_BACKEND_EVICTION_HIGH_WATER_MARK_PERMILLE,
    SQL_BACKEND_IDLE_TIME_EVICTION_HIGH_WATER_MARK_PERMILLE,
    SQL_BACKEND_MAX_FILE_RATIO_DENOMINATOR, SQL_BACKEND_MIN_FILE_SIZE_LIMIT,
    SQL_BACKEND_STATIC_RESOURCE_SIZE,
};
use net_http_s4::disk_cache::{RangeResult, RangeResultCallback};

#[path = "sql_persistent_store_unittest/eviction_shard.rs"]
mod eviction_shard;

#[path = "sql_persistent_store_unittest/eviction_tests.rs"]
mod eviction_tests;
#[path = "sql_persistent_store_unittest/index_tests.rs"]
mod index_tests;

#[path = "sql_persistent_store_unittest/vacuum_tests.rs"]
mod vacuum_tests;

use eviction_shard::{browser_is_idle, EvictionSettings, EvictionState, ShardFlags};

/// `base::Time::Min()`.
const TIME_MIN: Time = Time::from_origin(TimeDelta::MIN);

/// `kDefaultMaxBytes` of the C++ tests: 10 MB.
const DEFAULT_MAX_BYTES: i64 = 10 * 1024 * 1024;

/// The max bytes that a shard works out from the free disk space when the
/// store is given 0. The C++ shard reads the disk. The fake has no disk, so it
/// reports this value.
const FAKE_FREE_DISK_MAX_BYTES: i64 = 100 * 1024 * 1024;

/// `ReadEntryDataInternal` on the blobs of one entry, without checksums. The
/// caller has checked the arguments. A sparse read stops at the first gap, and
/// a read of a body fills the gaps with zeros up to `body_end`.
fn read_blobs(
    blobs: Option<&BTreeMap<i64, Vec<u8>>>,
    offset: i64,
    buf_len: i32,
    body_end: i64,
    sparse_reading: bool,
) -> Vec<u8> {
    let buffer_len = i64::from(buf_len).min(i64::MAX - offset);
    let read_end = offset + buffer_len;
    let mut out: Vec<u8> = Vec::new();
    let Some(blobs) = blobs else {
        return if sparse_reading {
            out
        } else {
            let last = (body_end - offset).clamp(0, buffer_len);
            vec![0; usize::try_from(last).unwrap_or(0)]
        };
    };
    for (&start, blob) in blobs {
        let blob_end = start.saturating_add(len_i64(blob));
        if start >= read_end || blob_end <= offset {
            continue;
        }
        let copy_start = offset.max(start);
        let copy_end = read_end.min(blob_end);
        let pos_in_buffer = usize::try_from(copy_start - offset).unwrap_or(0);
        if out.len() < pos_in_buffer {
            if sparse_reading {
                return out;
            }
            out.resize(pos_in_buffer, 0);
        }
        let from = usize::try_from(copy_start - start).unwrap_or(0);
        let to = usize::try_from(copy_end - start).unwrap_or(0);
        out.extend_from_slice(blob.get(from..to).unwrap_or(&[]));
    }
    if sparse_reading {
        return out;
    }
    let last_pos = (body_end - offset).clamp(0, buffer_len);
    let last_pos = usize::try_from(last_pos).unwrap_or(0);
    if out.len() < last_pos {
        out.resize(last_pos, 0);
    }
    out
}

/// `GetEntryAvailableRangeInternal` on the blobs of one entry: the first run
/// of contiguous data in `[offset, offset + len)`.
fn available_range(blobs: Option<&BTreeMap<i64, Vec<u8>>>, offset: i64, len: i32) -> RangeResult {
    let len = i64::from(len).min(i64::MAX - offset);
    let end = offset + len;
    let mut available: Option<(i64, i64)> = None;
    if let Some(blobs) = blobs {
        for (&start, blob) in blobs {
            let blob_end = start.saturating_add(len_i64(blob));
            if start >= end || blob_end <= offset {
                continue;
            }
            match available {
                None => available = Some((offset.max(start), blob_end.min(end))),
                Some((range_start, range_end)) => {
                    if range_end == start {
                        available = Some((range_start, blob_end.min(end)));
                    } else {
                        return RangeResult::from_range(
                            range_start,
                            i32::try_from(range_end - range_start).unwrap_or(i32::MAX),
                        );
                    }
                }
            }
        }
    }
    match available {
        Some((range_start, range_end)) => RangeResult::from_range(
            range_start,
            i32::try_from(range_end - range_start).unwrap_or(i32::MAX),
        ),
        None => RangeResult::from_range(offset, 0),
    }
}

/// `i64` length of a byte string, saturated at `i64::MAX`.
fn len_i64(bytes: &[u8]) -> i64 {
    i64::try_from(bytes.len()).unwrap_or(i64::MAX)
}

/// One row of the in-memory `resources` table, with its blobs.
#[derive(Clone, Debug)]
struct Row {
    key: String,
    hash: CacheEntryKeyHash,
    res_id: ResId,
    last_used: Time,
    /// The head of the entry. Empty for a new entry.
    head: Vec<u8>,
    /// The body, as blobs keyed by their offset. The blobs do not overlap.
    blobs: BTreeMap<i64, Vec<u8>>,
    /// The `body_end` column.
    body_end: i64,
    /// The `hints` column.
    hints: u8,
    /// A doomed entry stays in the table until it is deleted, as in C++.
    doomed: bool,
    /// The `bytes_usage` column when a test has set it with SQL. `None` means
    /// that it is derived from the row.
    bytes_usage_override: Option<i64>,
}

impl Row {
    /// The sum of the blob sizes.
    fn blob_bytes(&self) -> i64 {
        self.blobs
            .values()
            .map(|blob| len_i64(blob))
            .fold(0_i64, i64::saturating_add)
    }

    /// `bytes_usage`: the key, the head and the blobs. The static size of an
    /// entry is added by [`StoreStatus::get_estimated_disk_usage`].
    fn bytes_usage(&self) -> i64 {
        if let Some(value) = self.bytes_usage_override {
            return value;
        }
        len_i64(self.key.as_bytes())
            .saturating_add(len_i64(&self.head))
            .saturating_add(self.blob_bytes())
    }
}

/// The contents of one fake database. A store has one for each of its shards.
/// The test keeps a handle, so the database outlives the store, as a file does.
#[derive(Default)]
pub struct MemoryDb {
    rows: Vec<Row>,
    next_res_id: i64,
    /// Set by `SetSimulateDbFailureForTesting`: `initialize` then fails.
    simulate_failure: bool,
    /// `PRAGMA freelist_count`. SQLite moves the pages of a deleted row to the
    /// freelist. The fake counts [`PAGE_SIZE`] bytes of a deleted row as one
    /// page, rounded up, and `MaybeRunIncrementalVacuum` gives them back.
    freelist_pages: i64,
    /// Whether the database has been created: the C++ `!DoesTableExist`.
    created: bool,
    /// `PRAGMA auto_vacuum`: 0 for none, 2 for incremental.
    auto_vacuum: i64,
}

/// The page size that the fake uses to count freed pages.
const PAGE_SIZE: i64 = 4096;

/// The number of pages that the data of a row of `bytes` bytes occupies.
fn pages_of(bytes: i64) -> i64 {
    bytes.max(0).saturating_add(PAGE_SIZE - 1) / PAGE_SIZE
}

/// A handle to a [`MemoryDb`].
pub type MemoryDbHandle = Rc<RefCell<MemoryDb>>;

/// A new, empty database.
pub fn new_db() -> MemoryDbHandle {
    Rc::new(RefCell::new(MemoryDb {
        next_res_id: 1,
        ..Default::default()
    }))
}

impl MemoryDb {
    /// Removes the row at `index`, and moves its pages to the freelist.
    fn free_row(&mut self, index: usize) {
        let pages = pages_of(self.rows[index].bytes_usage());
        self.freelist_pages = self.freelist_pages.saturating_add(pages);
        self.rows.remove(index);
    }

    /// Sets `body_end` of the row with `res_id`, as the test's SQL `UPDATE` does.
    fn set_body_end(&mut self, res_id: ResId, body_end: i64) {
        if let Some(index) = self.index_of(res_id) {
            self.rows[index].body_end = body_end;
        }
    }

    /// Sets `last_used` of the row of `key`, as the test's SQL `UPDATE` does.
    fn set_last_used(&mut self, key: &str, last_used: Time) {
        if let Some(index) = self.rows.iter().position(|row| row.key == key) {
            self.rows[index].last_used = last_used;
        }
    }

    /// The index of the live (not doomed) row for `key`.
    fn live_index(&self, key: &str) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| !row.doomed && row.key == key)
    }

    /// The index of the row with `res_id`.
    fn index_of(&self, res_id: ResId) -> Option<usize> {
        self.rows.iter().position(|row| row.res_id == res_id)
    }

    /// The live entries, as `GetEntryCount` counts them. A doomed entry does
    /// not count.
    fn live_entry_count(&self) -> i32 {
        i32::try_from(self.rows.iter().filter(|row| !row.doomed).count()).unwrap_or(i32::MAX)
    }

    /// The size of the live entries, without the static size of each entry.
    fn live_total_size(&self) -> i64 {
        self.rows
            .iter()
            .filter(|row| !row.doomed)
            .map(Row::bytes_usage)
            .fold(0_i64, i64::saturating_add)
    }

    /// Sets `bytes_usage` of the rows of `key`, as the test's SQL `UPDATE` does.
    fn set_bytes_usage(&mut self, key: &str, bytes_usage: i64) {
        for row in self.rows.iter_mut().filter(|row| row.key == key) {
            row.bytes_usage_override = Some(bytes_usage);
        }
    }

    /// `CalculateSizeOfEntriesBetweenInternal`: the sum of `bytes_usage` and the
    /// static size of each live entry whose `last_used` is in
    /// `[initial_time, end_time)`. The full range gives the store status.
    fn size_of_entries_between(&self, initial_time: Time, end_time: Time) -> i64 {
        if initial_time == TIME_MIN && end_time == Time::MAX {
            return self.store_status().get_estimated_disk_usage();
        }
        self.rows
            .iter()
            .filter(|row| !row.doomed && row.last_used >= initial_time && row.last_used < end_time)
            .map(|row| {
                row.bytes_usage()
                    .saturating_add(i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE))
            })
            .fold(0_i64, i64::saturating_add)
    }

    fn store_status(&self) -> StoreStatus {
        StoreStatus {
            entry_count: self.live_entry_count(),
            total_size: self.live_total_size(),
        }
    }

    fn allocate_res_id(&mut self) -> ResId {
        let id = self.next_res_id;
        self.next_res_id += 1;
        SqlPersistentStoreResId(id)
    }

    /// Adds a live row for `key`, and returns its entry info.
    fn insert_row(&mut self, key: &CacheEntryKey, creation_time: Time) -> EntryInfo {
        let res_id = self.allocate_res_id();
        let row = Row {
            key: key.string().to_owned(),
            hash: key.hash(),
            res_id,
            last_used: creation_time,
            head: Vec::new(),
            blobs: BTreeMap::new(),
            body_end: 0,
            hints: 0,
            doomed: false,
            bytes_usage_override: None,
        };
        let info = entry_info_of(&row, false);
        self.rows.push(row);
        info
    }

    /// The number of rows in the table, as `CountResourcesTable` counts them.
    fn count_resources_table(&self) -> i64 {
        i64::try_from(self.rows.len()).unwrap_or(i64::MAX)
    }

    /// The number of doomed rows for `key`, as `CountDoomedResourcesTable`.
    fn count_doomed_resources_table(&self, key: &str) -> i64 {
        i64::try_from(
            self.rows
                .iter()
                .filter(|row| row.doomed && row.key == key)
                .count(),
        )
        .unwrap_or(i64::MAX)
    }

    /// `TrimOverlappingBlobs` on `row`: removes the parts of the blobs that
    /// lie in `[offset, end)`, and keeps the parts before `offset`, and after
    /// `end` unless `truncate`. Returns the change of the blob sizes.
    fn trim_overlapping(row: &mut Row, offset: i64, end: i64, truncate: bool) -> i64 {
        if offset == end && (!truncate || end == 0) {
            return 0;
        }
        let mut size_delta = 0_i64;
        let overlapping: Vec<i64> = row
            .blobs
            .iter()
            .filter(|(start, blob)| **start < end && start.saturating_add(len_i64(blob)) > offset)
            .map(|(start, _)| *start)
            .collect();
        for start in overlapping {
            let Some(blob) = row.blobs.remove(&start) else {
                continue;
            };
            let blob_end = start.saturating_add(len_i64(&blob));
            size_delta = size_delta.saturating_sub(len_i64(&blob));
            if start < offset {
                let keep = usize::try_from(offset - start).unwrap_or(0);
                let left = blob.get(..keep).unwrap_or(&[]).to_vec();
                size_delta = size_delta.saturating_add(len_i64(&left));
                row.blobs.insert(start, left);
            }
            if !truncate && end < blob_end {
                let skip = usize::try_from(end - start).unwrap_or(usize::MAX);
                let right = blob.get(skip..).unwrap_or(&[]).to_vec();
                size_delta = size_delta.saturating_add(len_i64(&right));
                row.blobs.insert(end, right);
            }
        }
        size_delta
    }

    /// `TruncateBlobsAfter` on `row`: removes the blobs that start at or after
    /// `truncate_offset`. Returns the change of the blob sizes.
    fn truncate_blobs_after(row: &mut Row, truncate_offset: i64) -> i64 {
        let starts: Vec<i64> = row
            .blobs
            .range(truncate_offset..)
            .map(|(s, _)| *s)
            .collect();
        let mut size_delta = 0_i64;
        for start in starts {
            if let Some(blob) = row.blobs.remove(&start) {
                size_delta = size_delta.saturating_sub(len_i64(&blob));
            }
        }
        size_delta
    }

    /// `WriteEntryBodyDataHelper` on `row`, without the check of `body_end`.
    /// Returns the change of the blob sizes and the new body end.
    fn write_body(
        row: &mut Row,
        offset: i64,
        data: &[u8],
        old_body_end: i64,
        truncate: bool,
    ) -> Result<(i64, i64), Error> {
        let buf_len = len_i64(data);
        let write_end = offset.checked_add(buf_len).ok_or(Error::InvalidArgument)?;
        let new_body_end = if truncate {
            write_end
        } else {
            write_end.max(old_body_end)
        };
        let body_end_delta = new_body_end.saturating_sub(old_body_end);
        let mut size_delta = 0_i64;
        if offset < old_body_end {
            size_delta =
                size_delta.saturating_add(Self::trim_overlapping(row, offset, write_end, truncate));
        }
        if body_end_delta < 0 {
            size_delta = size_delta.saturating_add(Self::truncate_blobs_after(row, new_body_end));
        }
        if !data.is_empty() {
            size_delta = size_delta.saturating_add(buf_len);
            row.blobs.insert(offset, data.to_vec());
        }
        Ok((size_delta, new_body_end))
    }
}

/// Gathers the bytes of a write buffer, as `WriteEntryBodyDataHelper` does.
/// Returns `None` where C++ rejects the buffer with `kInvalidArgument`.
fn gather_write_buffer(buffer: &EntryWriteBuffer) -> Option<Vec<u8>> {
    let size = usize::try_from(buffer.size).ok()?;
    if buffer.buffers.is_empty() {
        return (size == 0).then(Vec::new);
    }
    let mut bytes = Vec::with_capacity(size);
    for chunk in &buffer.buffers {
        bytes.extend_from_slice(chunk.span());
    }
    if bytes.len() < size {
        return None;
    }
    bytes.truncate(size);
    Some(bytes)
}

/// A buffer with the bytes of `head`, as the shard gives it for an open entry.
fn head_buffer(head: &[u8]) -> Rc<GrowableIOBuffer> {
    let mut buffer = GrowableIOBuffer::new();
    buffer.set_capacity(i32::try_from(head.len()).unwrap_or(i32::MAX));
    buffer.span_mut().copy_from_slice(head);
    Rc::new(buffer)
}

/// The entry info of a row, as the shard gives it. An opened entry has its
/// head, and a created one has none.
fn entry_info_of(row: &Row, opened: bool) -> EntryInfo {
    EntryInfo {
        res_id: row.res_id,
        last_used: row.last_used,
        body_end: row.body_end,
        head: opened.then(|| head_buffer(&row.head)),
        shared_cache_resource_id: None,
        shared_cache_handle: None,
        shared_cache_blob_handle: None,
        opened,
    }
}

/// Stops a method that the tests do not reach yet. A test that reaches one
/// fails at once, rather than passing with a made-up answer.
fn not_modeled(method: &str) -> ! {
    panic!("the fake shard does not model {method} yet")
}

/// The callbacks of a [`MemoryShard`] that it has not run yet.
///
/// While `defer` is set, the shard queues each callback instead of running it,
/// as the C++ shard posts its callbacks to its task runner. The shard owns the
/// queue strongly, and the test keeps a [`Weak`] handle. So when the store is
/// dropped, the queued callbacks are dropped with it and never run.
#[derive(Default)]
pub struct PendingCallbacks {
    defer: bool,
    queue: VecDeque<Box<dyn FnOnce()>>,
}

/// The handle that a test keeps of the queue of a shard.
pub type PendingHandle = Weak<RefCell<PendingCallbacks>>;

/// `FlushPendingTask()` of the fixture: runs the queued callbacks, including
/// the callbacks that a callback queues in turn. Nothing runs if the shard has
/// been dropped.
pub fn flush_pending(pending: &PendingHandle) {
    while let Some(queue) = pending.upgrade() {
        // The borrow ends before the callback runs, so that a callback can
        // queue another callback.
        let next = queue.borrow_mut().queue.pop_front();
        match next {
            Some(run) => run(),
            None => break,
        }
    }
}

/// Sets whether the shard whose queue is `pending` defers its callbacks. Does
/// nothing if the shard has been dropped.
pub fn set_defer(pending: &PendingHandle, defer: bool) {
    if let Some(queue) = pending.upgrade() {
        queue.borrow_mut().defer = defer;
    }
}

/// A shard that keeps its entries in a [`MemoryDb`].
pub struct MemoryShard {
    db: MemoryDbHandle,
    histograms: Histograms,
    /// The flags that the eviction reads too: `index_loaded`, `initialized`
    /// and `closed`.
    flags: Rc<ShardFlags>,
    /// The doomed entries that the next cleanup deletes, sorted by ID.
    to_be_deleted: RefCell<Vec<ResId>>,
    /// The entries doomed before the index was loaded. `LoadInMemoryIndex`
    /// leaves them out of the cleanup list, as the C++ does with
    /// `pending_doomed_hash_and_res_ids_`.
    pending_doomed_res_ids: RefCell<Vec<ResId>>,
    /// `kSqlDiskCacheLoadIndexOnInit`: `Initialize` loads the index.
    load_index_on_init: bool,
    /// The ID of this shard, which the iterators carry.
    shard_id: SqlPersistentStoreShardId,
    /// The callbacks that this shard has queued or will queue.
    pending: Rc<RefCell<PendingCallbacks>>,
    /// The eviction of this shard, and its pending targets.
    eviction: Rc<EvictionState>,
    /// `kSqlDiskCacheIncrementalVacuum`: a new database uses incremental
    /// auto-vacuum.
    incremental_vacuum: bool,
    /// `kSqlDiskCacheIncrementalVacuumPageCount`: the pages that one step of
    /// the vacuum gives back.
    vacuum_page_count: i32,
}

impl MemoryShard {
    pub fn new(
        db: MemoryDbHandle,
        histograms: Histograms,
        load_index_on_init: bool,
        shard_id: SqlPersistentStoreShardId,
        eviction: EvictionSettings,
        clock: Arc<SharedClock>,
    ) -> Self {
        let pending = Rc::new(RefCell::new(PendingCallbacks::default()));
        let flags = Rc::new(ShardFlags::default());
        Self {
            db: db.clone(),
            histograms,
            flags: flags.clone(),
            to_be_deleted: RefCell::new(Vec::new()),
            pending_doomed_res_ids: RefCell::new(Vec::new()),
            load_index_on_init,
            shard_id,
            eviction: Rc::new(EvictionState::new(
                db,
                pending.clone(),
                flags,
                shard_id,
                clock,
                eviction,
            )),
            pending,
            incremental_vacuum: SQL_DISK_CACHE_INCREMENTAL_VACUUM.default,
            vacuum_page_count: SQL_DISK_CACHE_INCREMENTAL_VACUUM_PAGE_COUNT.default,
        }
    }

    /// Sets the incremental vacuum flag and the number of pages that one step
    /// of the vacuum gives back.
    pub fn with_vacuum_settings(mut self, incremental_vacuum: bool, page_count: i32) -> Self {
        self.incremental_vacuum = incremental_vacuum;
        self.vacuum_page_count = page_count;
        self
    }

    /// The handle of the queue of this shard, for the test.
    pub fn pending_handle(&self) -> PendingHandle {
        Rc::downgrade(&self.pending)
    }

    /// Runs `run` now, or queues it while the shard defers its callbacks.
    fn deliver(&self, run: impl FnOnce() + 'static) {
        let defer = self.pending.borrow().defer;
        if defer {
            self.pending.borrow_mut().queue.push_back(Box::new(run));
        } else {
            run();
        }
    }

    /// `CheckDatabaseStatus` of the backend.
    fn check_database_status(&self) -> Result<(), Error> {
        self.eviction.check_status()
    }

    /// `Backend::MaybeRunIncrementalVacuumInternal`: gives back the freelist
    /// pages in steps of `vacuum_page_count`, while the browser is idle and
    /// `abort_flag` is not set. Returns true when every step ran.
    fn run_incremental_vacuum(&self, abort_flag: &AtomicBool) -> bool {
        if self.check_database_status().is_err() {
            return false;
        }
        let stopped = || !browser_is_idle() || abort_flag.load(Ordering::Relaxed);
        if stopped() {
            return false;
        }
        let page_count = i64::from(self.vacuum_page_count).max(1);
        let freelist = self.db.borrow().freelist_pages;
        let iterations = freelist.saturating_add(page_count - 1) / page_count;
        for _ in 0..iterations {
            if stopped() {
                return false;
            }
            let mut db = self.db.borrow_mut();
            let step = page_count.min(db.freelist_pages);
            db.freelist_pages -= step;
        }
        true
    }

    /// Whether the in-memory index is visible: it is loaded, and no eviction
    /// has moved it to its work.
    fn index_visible(&self) -> bool {
        self.flags.index_loaded.get() && !self.eviction.in_flight.get()
    }

    /// Loads the in-memory index: the doomed entries become the entries that
    /// the next cleanup deletes. The index is loaded again when it is already
    /// loaded, as the backend does, so the result is the same.
    fn load_index_now(&self) {
        let pending = std::mem::take(&mut *self.pending_doomed_res_ids.borrow_mut());
        let mut ids: Vec<ResId> = self
            .db
            .borrow()
            .rows
            .iter()
            .filter(|row| row.doomed && !pending.contains(&row.res_id))
            .map(|row| row.res_id)
            .collect();
        ids.sort();
        *self.to_be_deleted.borrow_mut() = ids;
        self.eviction.index_overrides.borrow_mut().clear();
        self.flags.index_loaded.set(true);
    }

    /// `WriteEntryDataAndMetadataInternal` of the shard. The head is replaced
    /// when it is given, and the hints when they are given. A new entry is
    /// created when `res_id` is `None`.
    #[allow(clippy::too_many_arguments)]
    fn write_entry_data_and_metadata_in_db(
        &self,
        key: &CacheEntryKey,
        res_id: Option<ResId>,
        old_body_end: Option<i64>,
        buffer: &EntryWriteBuffer,
        last_used: Time,
        new_hints: Option<MemoryEntryDataHints>,
        head_buffer: Option<&dyn IOBuffer>,
        doomed_new_entry: bool,
    ) -> ResIdOrError {
        let data = gather_write_buffer(buffer).ok_or(Error::InvalidArgument)?;
        let head: Option<Vec<u8>> = head_buffer.map(|head| head.span().to_vec());
        let mut db = self.db.borrow_mut();
        let is_new = res_id.is_none();
        let mut row = match res_id {
            None => {
                // `CHECK_EQ(old_body_end.value_or(0), 0)` and
                // `CHECK_EQ(old_body_end.has_value(), buffer.size != 0)`.
                assert_eq!(
                    old_body_end.unwrap_or(0),
                    0,
                    "a new entry has no body end yet"
                );
                assert_eq!(
                    old_body_end.is_some(),
                    buffer.size != 0,
                    "a body is written only with a body end"
                );
                let new_res_id = db.allocate_res_id();
                Row {
                    key: key.string().to_owned(),
                    hash: key.hash(),
                    res_id: new_res_id,
                    last_used,
                    head: Vec::new(),
                    blobs: BTreeMap::new(),
                    body_end: buffer.offset.saturating_add(buffer.size.into()),
                    hints: 0,
                    doomed: doomed_new_entry,
                    bytes_usage_override: None,
                }
            }
            Some(existing) => {
                // The metadata update only matches live entries.
                let index = db.index_of(existing).ok_or(Error::NotFound)?;
                if db.rows[index].doomed {
                    return Err(Error::NotFound);
                }
                db.rows[index].clone()
            }
        };
        if let Some(old_body_end) = old_body_end {
            let (_, new_body_end) =
                MemoryDb::write_body(&mut row, buffer.offset, &data, old_body_end, false)?;
            if is_new {
                // A new row has no UPDATE, so its body end is the new one.
                row.body_end = new_body_end;
            } else {
                // The stored body end must be the one the caller had.
                let returned_body_end = row.body_end.saturating_add(new_body_end - old_body_end);
                if returned_body_end != new_body_end {
                    return Err(Error::BodyEndMismatch);
                }
                row.body_end = new_body_end;
            }
        }
        if let Some(head) = head {
            row.head = head;
        }
        row.last_used = last_used;
        if let Some(hints) = new_hints {
            row.hints = hints.value();
            self.eviction
                .index_overrides
                .borrow_mut()
                .remove(&row.res_id);
        }
        let res_id = row.res_id;
        if is_new {
            db.rows.push(row);
        } else {
            let index = db.index_of(res_id).ok_or(Error::NotFound)?;
            db.rows[index] = row;
        }
        Ok(res_id)
    }

    /// The `WriteEntryDataInternal` of the shard, on the table of this shard.
    /// The rows change only when the whole write succeeds, as a transaction.
    #[allow(clippy::too_many_arguments)]
    fn write_entry_data_in_db(
        &self,
        key: &CacheEntryKey,
        res_id_or_last_used_time: &ResIdOrTime,
        old_body_end: i64,
        buffer: &EntryWriteBuffer,
        truncate: bool,
        doomed_new_entry: bool,
        sparse_write: bool,
        header_size: i64,
        max_sparse_data_size: i64,
    ) -> ResIdOrError {
        let data = gather_write_buffer(buffer).ok_or(Error::InvalidArgument)?;
        if old_body_end < 0 || buffer.offset < 0 {
            return Err(Error::InvalidArgument);
        }
        let mut db = self.db.borrow_mut();
        match res_id_or_last_used_time {
            ResIdOrTime::Time(last_used) => {
                // `CHECK_EQ(old_body_end, 0)`.
                assert_eq!(old_body_end, 0, "a new entry has no body end yet");
                let res_id = db.allocate_res_id();
                let mut row = Row {
                    key: key.string().to_owned(),
                    hash: key.hash(),
                    res_id,
                    last_used: *last_used,
                    head: Vec::new(),
                    blobs: BTreeMap::new(),
                    body_end: buffer.offset.saturating_add(buffer.size.into()),
                    hints: 0,
                    doomed: doomed_new_entry,
                    bytes_usage_override: None,
                };
                let (_, new_body_end) =
                    MemoryDb::write_body(&mut row, buffer.offset, &data, 0, truncate)?;
                // `CHECK_EQ(body_end_delta, body_end_for_new_entry)`.
                assert_eq!(new_body_end, row.body_end, "body end of a new entry");
                db.rows.push(row);
                Ok(res_id)
            }
            ResIdOrTime::ResId(res_id) => {
                let index = db.index_of(*res_id).ok_or(Error::NotFound)?;
                let mut row = db.rows[index].clone();
                let (mut size_delta, new_body_end) =
                    MemoryDb::write_body(&mut row, buffer.offset, &data, old_body_end, truncate)?;
                // `UpdateResourceForWriteEntry`: the stored body end must be
                // the one the caller had.
                let returned_body_end = row.body_end.saturating_add(new_body_end - old_body_end);
                if returned_body_end != new_body_end {
                    return Err(Error::BodyEndMismatch);
                }
                row.body_end = new_body_end;
                if row.doomed {
                    size_delta = 0;
                }
                // Truncate the older sparse data when the sparse data is too large.
                if sparse_write {
                    let sparse_size = row
                        .bytes_usage()
                        .saturating_sub(len_i64(key.string().as_bytes()))
                        .saturating_sub(header_size);
                    if sparse_size > max_sparse_data_size {
                        let start = buffer.offset;
                        let end = start.saturating_add(buffer.size.into());
                        let before = MemoryDb::trim_overlapping(&mut row, 0, start, false);
                        let after = MemoryDb::trim_overlapping(&mut row, end, i64::MAX, false);
                        if !row.doomed {
                            size_delta = size_delta.saturating_add(before).saturating_add(after);
                        }
                    }
                }
                let _ = size_delta;
                db.rows[index] = row;
                Ok(*res_id)
            }
        }
    }
}

impl BackendShard for MemoryShard {
    fn initialize(&self, user_max_bytes: i64, callback: Box<dyn FnOnce(InitResultOrError)>) {
        let result = {
            let db = self.db.borrow();
            if db.simulate_failure {
                Err(Error::FailedForTesting)
            } else {
                // Only shard 0 reports the max bytes to the store, as in C++.
                let max_bytes = if user_max_bytes == 0 {
                    FAKE_FREE_DISK_MAX_BYTES
                } else {
                    user_max_bytes
                };
                Ok(InitResult::new(
                    Some(max_bytes),
                    &db.store_status(),
                    0,
                    None,
                ))
            }
        };
        if result.is_ok() {
            self.flags.initialized.set(true);
            let mut db = self.db.borrow_mut();
            if !db.created {
                // `is_new_db`: the C++ sets `PRAGMA auto_vacuum` before it
                // creates the tables.
                if self.incremental_vacuum {
                    db.auto_vacuum = 2;
                }
                db.created = true;
            }
        }
        if result.is_ok() && self.load_index_on_init {
            self.load_index_now();
        }
        self.deliver(move || callback(result));
    }

    fn open_or_create_entry(&self, key: &CacheEntryKey, callback: EntryInfoOrErrorCallback) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        let result = {
            let mut db = self.db.borrow_mut();
            match db.live_index(key.string()) {
                Some(index) => Ok(entry_info_of(&db.rows[index], true)),
                None => Ok(db.insert_row(key, Time::default())),
            }
        };
        self.deliver(move || callback(result));
    }

    fn open_entry(&self, key: &CacheEntryKey, callback: EntryInfoOrErrorCallback) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        let result = {
            let db = self.db.borrow();
            match db.live_index(key.string()) {
                Some(index) => Ok(entry_info_of(&db.rows[index], true)),
                None => Err(Error::NotFound),
            }
        };
        self.deliver(move || callback(result));
    }

    fn create_entry(
        &self,
        key: &CacheEntryKey,
        creation_time: Time,
        callback: EntryInfoOrErrorCallback,
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        let result = {
            let mut db = self.db.borrow_mut();
            if db.live_index(key.string()).is_some() {
                Err(Error::AlreadyExists)
            } else {
                Ok(db.insert_row(key, creation_time))
            }
        };
        self.deliver(move || callback(result));
    }

    fn doom_entry(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        _accept_index_mismatch: bool,
        callback: ErrorCallback,
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(error));
            return;
        }
        let error = {
            let mut db = self.db.borrow_mut();
            match db.live_index(key.string()) {
                Some(index) if db.rows[index].res_id == res_id => {
                    db.rows[index].doomed = true;
                    Error::Ok
                }
                _ => Error::NotFound,
            }
        };
        if error == Error::Ok && !self.flags.index_loaded.get() {
            self.pending_doomed_res_ids.borrow_mut().push(res_id);
        }
        self.deliver(move || callback(error));
    }

    fn delete_doomed_entry(
        &self,
        key: &CacheEntryKey,
        res_id: ResId,
        callback: DeletedSharedCacheResourceOrErrorCallback,
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        let result = {
            let mut db = self.db.borrow_mut();
            let index = db
                .rows
                .iter()
                .position(|row| row.doomed && row.key == key.string() && row.res_id == res_id);
            match index {
                Some(index) => {
                    db.free_row(index);
                    Ok(None)
                }
                None => Err(Error::NotFound),
            }
        };
        self.deliver(move || callback(result));
    }

    fn delete_live_entry(
        &self,
        key: &CacheEntryKey,
        callback: DeletedSharedCacheResourcesOrErrorCallback,
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        let result = {
            let mut db = self.db.borrow_mut();
            match db.live_index(key.string()) {
                Some(index) => {
                    db.free_row(index);
                    Ok(Vec::new())
                }
                None => Err(Error::NotFound),
            }
        };
        self.deliver(move || callback(result));
    }

    fn delete_all_entries(&self, callback: RepeatingCallback<Error>) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(error));
            return;
        }
        {
            let mut db = self.db.borrow_mut();
            let pages: i64 = db.rows.iter().map(|row| pages_of(row.bytes_usage())).sum();
            db.freelist_pages = db.freelist_pages.saturating_add(pages);
            db.rows.clear();
        }
        self.deliver(move || callback(Error::Ok));
    }

    fn delete_live_entries_between(
        &self,
        initial_time: Time,
        end_time: Time,
        excluded: BTreeSet<ResId>,
        callback: RepeatingCallback<DeletedSharedCacheResourcesOrError>,
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        // `last_used >= initial_time AND last_used < end_time AND doomed = 0`.
        let result = {
            let mut db = self.db.borrow_mut();
            let deleted: Vec<ResId> = db
                .rows
                .iter()
                .filter(|row| {
                    !row.doomed
                        && row.last_used >= initial_time
                        && row.last_used < end_time
                        && !excluded.contains(&row.res_id)
                })
                .map(|row| row.res_id)
                .collect();
            let pages: i64 = db
                .rows
                .iter()
                .filter(|row| deleted.contains(&row.res_id))
                .map(|row| pages_of(row.bytes_usage()))
                .sum();
            db.freelist_pages = db.freelist_pages.saturating_add(pages);
            db.rows.retain(|row| !deleted.contains(&row.res_id));
            // This fake has no shared cache, so nothing is deleted from one.
            Ok(Vec::new())
        };
        self.deliver(move || callback(result));
    }

    fn update_entry_last_used_by_key(
        &self,
        key: &CacheEntryKey,
        last_used: Time,
        callback: ErrorCallback,
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(error));
            return;
        }
        let error = {
            let mut db = self.db.borrow_mut();
            match db.live_index(key.string()) {
                Some(index) => {
                    db.rows[index].last_used = last_used;
                    Error::Ok
                }
                None => Error::NotFound,
            }
        };
        self.deliver(move || callback(error));
    }

    fn write_entry_data_and_metadata(
        &self,
        key: &CacheEntryKey,
        res_id: Option<ResId>,
        old_body_end: Option<i64>,
        buffer: EntryWriteBuffer,
        last_used: Time,
        new_hints: Option<MemoryEntryDataHints>,
        head_buffer: Option<Rc<dyn IOBuffer>>,
        _header_size_delta: i64,
        doomed_new_entry: bool,
        callback: ResIdOrErrorCallback,
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        let result = self.write_entry_data_and_metadata_in_db(
            key,
            res_id,
            old_body_end,
            &buffer,
            last_used,
            new_hints,
            head_buffer.as_deref(),
            doomed_new_entry,
        );
        // The shard records the corrupt results, as the C++ backend does.
        if let Err(error @ (Error::InvalidData | Error::BodyEndMismatch)) = result {
            self.histograms.record(
                "Net.SqlDiskCache.Backend.WriteEntryDataAndMetadata.ResultWithCorruption",
                error as i64,
            );
        }
        self.deliver(move || callback(result));
    }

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
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        let result = self.write_entry_data_in_db(
            key,
            res_id_or_last_used_time,
            old_body_end,
            &buffer,
            truncate,
            doomed_new_entry,
            sparse_write,
            header_size,
            max_sparse_data_size,
        );
        self.deliver(move || callback(result));
    }

    fn read_entry_data(
        &self,
        _key: &CacheEntryKey,
        res_id: ResId,
        offset: i64,
        buffer: Rc<dyn IOBuffer>,
        buf_len: i32,
        body_end: i64,
        sparse_reading: bool,
        callback: ReadResultOrErrorCallback,
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        // `ReadEntryDataInternal`: the arguments are checked first.
        let valid = offset >= 0 && buf_len >= 0 && i64::from(buf_len) <= i64::from(buffer.size());
        if !valid {
            self.deliver(move || callback(Err(Error::InvalidArgument)));
            return;
        }
        let bytes = {
            let db = self.db.borrow();
            let blobs = db.index_of(res_id).map(|index| &db.rows[index].blobs);
            read_blobs(blobs, offset, buf_len, body_end, sparse_reading)
        };
        // The buffer is shared, so the read fills it once, as the C++ read
        // writes the caller's buffer.
        assert!(
            buffer.fill(&bytes),
            "the read buffer must be a FillOnceIOBuffer in the fake"
        );
        let read_bytes = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
        let result = Ok(ReadResult {
            read_bytes,
            cache_buffer: None,
            cache_buffer_offset: 0,
        });
        self.deliver(move || callback(result));
    }

    fn move_blobs_to_shared_cache(
        &self,
        _key: &CacheEntryKey,
        _res_id: ResId,
        _shared_cache_resource_id: SqlSharedCacheResourceId,
        _callback: ErrorCallback,
    ) {
        not_modeled("MoveBlobsToSharedCache")
    }

    fn get_entry_available_range(
        &self,
        _key: &CacheEntryKey,
        res_id: ResId,
        offset: i64,
        len: i32,
        callback: RangeResultCallback,
    ) {
        if self.check_database_status().is_err() {
            // The default RangeResult is an error with no range.
            self.deliver(move || callback(RangeResult::default()));
            return;
        }
        let result = {
            let db = self.db.borrow();
            let blobs = db.index_of(res_id).map(|index| &db.rows[index].blobs);
            available_range(blobs, offset, len)
        };
        self.deliver(move || callback(result));
    }

    fn calculate_size_of_entries_between(
        &self,
        initial_time: Time,
        end_time: Time,
        callback: RepeatingCallback<Int64OrError>,
    ) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(Err(error)));
            return;
        }
        let size = self
            .db
            .borrow()
            .size_of_entries_between(initial_time, end_time);
        self.deliver(move || callback(Ok(size)));
    }

    fn open_next_entry(
        &self,
        iterator: &EntryIterator,
        callback: OptionalEntryInfoWithKeyAndIteratorCallback,
    ) {
        if self.check_database_status().is_err() {
            self.deliver(move || callback(None));
            return;
        }
        // The live entry with the highest ID below the iterator's ID.
        let before = iterator.value().res_id;
        let result = {
            let db = self.db.borrow();
            db.rows
                .iter()
                .filter(|row| !row.doomed && row.res_id < before)
                .max_by_key(|row| row.res_id)
                .map(|row| EntryInfoWithKeyAndIterator {
                    info: EntryInfo {
                        opened: true,
                        ..entry_info_of(row, true)
                    },
                    key: make_key(&row.key),
                    iterator: EntryIterator(ResIdAndShardId::new(row.res_id, self.shard_id)),
                })
        };
        self.deliver(move || callback(result));
    }

    fn has_pending_eviction(&self) -> bool {
        self.has_pending_eviction_impl()
    }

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
    ) {
        self.start_eviction_impl(
            size_to_be_removed,
            excluded,
            is_idle_time_eviction,
            aggregator,
            eviction_abort_flag,
            remaining_mandatory_size,
            callback,
        );
    }

    fn resume_pending_eviction(
        &self,
        excluded: BTreeSet<ResId>,
        is_idle_time_eviction: bool,
        eviction_abort_flag: Arc<AtomicBool>,
        remaining_mandatory_size: Arc<AtomicI64>,
        callback: RepeatingCallback<EvictionResult>,
    ) {
        self.resume_pending_eviction_impl(
            excluded,
            is_idle_time_eviction,
            eviction_abort_flag,
            remaining_mandatory_size,
            callback,
        );
    }

    fn get_entry_count(&self) -> i32 {
        self.db.borrow().live_entry_count()
    }

    fn get_entry_count_async(&self, callback: RepeatingCallback<i32>) {
        let count = self.get_entry_count();
        self.deliver(move || callback(count));
    }

    fn get_size_of_all_entries(&self) -> i64 {
        self.db.borrow().store_status().get_estimated_disk_usage()
    }

    fn load_in_memory_index(&self, callback: RepeatingCallback<Error>) {
        if let Err(error) = self.check_database_status() {
            self.deliver(move || callback(error));
            return;
        }
        self.load_index_now();
        self.deliver(move || callback(Error::Ok));
    }

    fn maybe_run_cleanup_doomed_entries(
        &self,
        callback: DeletedSharedCacheResourcesOrErrorCallback,
    ) -> bool {
        let ids = std::mem::take(&mut *self.to_be_deleted.borrow_mut());
        if ids.is_empty() {
            return false;
        }
        {
            let mut db = self.db.borrow_mut();
            for id in &ids {
                if let Some(index) = db
                    .rows
                    .iter()
                    .position(|row| row.doomed && row.res_id == *id)
                {
                    db.rows.remove(index);
                }
            }
        }
        self.histograms.record(
            "Net.SqlDiskCache.DeleteDoomedEntriesCount",
            i64::try_from(ids.len()).unwrap_or(i64::MAX),
        );
        self.deliver(move || callback(Ok(Vec::new())));
        true
    }

    fn maybe_run_checkpoint(&self, _callback: Box<dyn FnOnce(bool)>) {
        not_modeled("MaybeRunCheckpoint")
    }

    fn maybe_run_incremental_vacuum(
        &self,
        abort_flag: Arc<AtomicBool>,
        callback: RepeatingCallback<bool>,
    ) {
        let ran = self.run_incremental_vacuum(&abort_flag);
        self.deliver(move || callback(ran));
    }

    fn get_index_state_for_hash(&self, key_hash: CacheEntryKeyHash) -> IndexState {
        if !self.index_visible() {
            return IndexState::NotReady;
        }
        let found = self
            .db
            .borrow()
            .rows
            .iter()
            .any(|row| !row.doomed && row.hash == key_hash);
        if found {
            IndexState::HashFound
        } else {
            IndexState::HashNotFound
        }
    }

    fn set_in_memory_entry_data_hints(
        &self,
        key_hash: CacheEntryKeyHash,
        res_id: ResId,
        hints: MemoryEntryDataHints,
    ) {
        if !self.index_visible() {
            return;
        }
        let db = self.db.borrow();
        if db
            .rows
            .iter()
            .any(|row| !row.doomed && row.hash == key_hash && row.res_id == res_id)
        {
            self.eviction
                .index_overrides
                .borrow_mut()
                .insert(res_id, hints.value());
        }
    }

    fn get_in_memory_entry_data_hints(
        &self,
        key_hash: CacheEntryKeyHash,
    ) -> Option<MemoryEntryDataHints> {
        if !self.index_visible() {
            return None;
        }
        let db = self.db.borrow();
        db.rows
            .iter()
            .find(|row| !row.doomed && row.hash == key_hash)
            .map(|row| MemoryEntryDataHints(self.eviction.index_hints(row.res_id, row.hints)))
    }

    fn enable_strict_corruption_check_for_testing(&self) {}

    fn set_simulate_db_failure_for_testing(&self, fail: bool) {
        self.db.borrow_mut().simulate_failure = fail;
    }

    fn raze_and_poison_for_testing(&self) {
        // The raze removes every row, and the database is closed.
        self.db.borrow_mut().rows.clear();
        self.flags.closed.set(true);
    }

    fn set_eviction_hook_for_testing(&self, hook: Rc<dyn Fn()>) {
        *self.eviction.hook.borrow_mut() = Some(hook);
    }
}

/// A `Clock` that the test moves. Clones share the time, and the store's clock
/// is one of them.
#[derive(Clone)]
pub struct SharedClock(Arc<Mutex<(Time, TimeTicks)>>);

impl SharedClock {
    /// A clock at one day after the Unix epoch.
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new((
            Time::UNIX_EPOCH + TimeDelta::from_days(1),
            TimeTicks::default() + TimeDelta::from_days(1),
        ))))
    }

    /// `AdvanceClock`: moves both the time and the ticks forward.
    pub fn advance(&self, delta: TimeDelta) {
        if let Ok(mut now) = self.0.lock() {
            now.0 = now.0 + delta;
            now.1 = now.1 + delta;
        }
    }

    /// The time now, `Time::Now()` in the test.
    pub fn time_now(&self) -> Time {
        self.0.lock().map(|now| now.0).unwrap_or_default()
    }
}

impl Clock for SharedClock {
    fn now(&self) -> Time {
        self.time_now()
    }
    fn now_ticks(&self) -> TimeTicks {
        self.0.lock().map(|now| now.1).unwrap_or_default()
    }
}

/// Runs the tasks at once, as a sequence that is current.
struct InlineRunner;

impl ShardTaskRunner for InlineRunner {
    fn runs_tasks_in_current_sequence(&self) -> bool {
        true
    }
    fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
        task();
    }
}

struct NoAsyncTaskManager;

impl SqlAsyncTaskManager for NoAsyncTaskManager {}

/// A feature list with the disk cache experiment on, and the given
/// parameters.
fn features_with(params: &[(&str, &str)]) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&DISK_CACHE_BACKEND_EXPERIMENT, true);
    for (name, value) in params {
        features.set_param(&DISK_CACHE_BACKEND_EXPERIMENT, name, value);
    }
    features
}

/// Builds a store with one [`MemoryShard`] for each database in `dbs`.
fn make_store(
    dbs: &[MemoryDbHandle],
    max_bytes: i64,
    features: FeatureList,
    histograms: Histograms,
) -> Rc<SqlPersistentStore> {
    make_store_with_clock(dbs, max_bytes, features, histograms, SharedClock::new())
}

/// [`make_store`] with the clock that the test moves.
fn make_store_with_clock(
    dbs: &[MemoryDbHandle],
    max_bytes: i64,
    features: FeatureList,
    histograms: Histograms,
    clock: SharedClock,
) -> Rc<SqlPersistentStore> {
    let clock = Arc::new(clock);
    let eviction = EvictionSettings::from_features(&features);
    let runners: Vec<Arc<dyn ShardTaskRunner>> = dbs
        .iter()
        .map(|_| Arc::new(InlineRunner) as Arc<dyn ShardTaskRunner>)
        .collect();
    let shards: Vec<Box<dyn BackendShard>> = dbs
        .iter()
        .enumerate()
        .map(|(index, db)| {
            Box::new(
                MemoryShard::new(
                    db.clone(),
                    histograms.clone(),
                    SQL_DISK_CACHE_LOAD_INDEX_ON_INIT.get(&features),
                    SqlPersistentStoreShardId(u8::try_from(index).unwrap_or(u8::MAX)),
                    eviction,
                    clock.clone(),
                )
                .with_vacuum_settings(
                    SQL_DISK_CACHE_INCREMENTAL_VACUUM.get(&features),
                    SQL_DISK_CACHE_INCREMENTAL_VACUUM_PAGE_COUNT.get(&features),
                ),
            ) as Box<dyn BackendShard>
        })
        .collect();
    SqlPersistentStore::new(
        features,
        histograms,
        clock,
        max_bytes,
        runners,
        shards,
        None,
        Box::new(NoAsyncTaskManager),
    )
}

/// The `CreateAndInitStore` of the fixture, with one shard.
fn create_and_init_store(db: &MemoryDbHandle) -> Rc<SqlPersistentStore> {
    let store = make_store(
        std::slice::from_ref(db),
        DEFAULT_MAX_BYTES,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);
    store
}

/// Calls an asynchronous store method, and returns what its callback got. The
/// fake calls its callbacks at once, so the callback has run when this returns.
fn run_sync<T: 'static>(start: impl FnOnce(Box<dyn FnOnce(T)>)) -> T {
    let slot = Rc::new(RefCell::new(None));
    let slot_for_callback = slot.clone();
    start(Box::new(move |value| {
        *slot_for_callback.borrow_mut() = Some(value);
    }));
    let value = slot.borrow_mut().take();
    value.expect("the fake shard calls its callback at once")
}

/// `Init()` of the fixture.
fn init(store: &SqlPersistentStore) -> Error {
    run_sync(|callback| store.initialize(callback))
}

/// `CreateEntry()` of the fixture.
fn sync_create_entry(store: &SqlPersistentStore, key: &CacheEntryKey) -> EntryInfoOrError {
    run_sync(|callback| store.create_entry(key, Time::default(), callback))
}

/// `CreateEntryAndGetResId()` of the fixture.
fn create_entry_and_get_res_id(store: &SqlPersistentStore, key: &CacheEntryKey) -> ResId {
    let info = sync_create_entry(store, key);
    assert!(
        info.is_ok(),
        "failed to create entry for key {}",
        key.string()
    );
    info.map(|info| info.res_id).unwrap_or_default()
}

/// `OpenEntry()` of the fixture.
fn sync_open_entry(store: &SqlPersistentStore, key: &CacheEntryKey) -> EntryInfoOrError {
    run_sync(|callback| store.open_entry(key, callback))
}

/// `OpenOrCreateEntry()` of the fixture.
fn sync_open_or_create_entry(store: &SqlPersistentStore, key: &CacheEntryKey) -> EntryInfoOrError {
    run_sync(|callback| store.open_or_create_entry(key, callback))
}

/// `DoomEntry()` of the fixture.
fn sync_doom_entry(store: &SqlPersistentStore, key: &CacheEntryKey, res_id: ResId) -> Error {
    run_sync(|callback| store.doom_entry(key, res_id, false, callback))
}

/// `DeleteDoomedEntry()` of the fixture.
fn sync_delete_doomed_entry(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
) -> Error {
    run_sync(|callback| store.delete_doomed_entry(key, res_id, callback))
}

/// `DeleteLiveEntry()` of the fixture.
fn sync_delete_live_entry(store: &SqlPersistentStore, key: &CacheEntryKey) -> Error {
    run_sync(|callback| store.delete_live_entry(key, callback))
}

/// `DeleteAllEntries()` of the fixture.
fn sync_delete_all_entries(store: &SqlPersistentStore) -> Error {
    run_sync(|callback| store.delete_all_entries(callback))
}

/// `LoadInMemoryIndex()` of the fixture: true when the load gives `kOk`.
fn sync_load_in_memory_index(store: &SqlPersistentStore) -> bool {
    run_sync(|callback| store.maybe_load_in_memory_index(callback)) == Error::Ok
}

fn make_key(name: &str) -> CacheEntryKey {
    CacheEntryKey::new(name.to_owned(), &FeatureList::default())
}

/// The size that a new entry with `key` has.
fn size_of_key(name: &str) -> i64 {
    i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE) + i64::try_from(name.len()).unwrap_or(0)
}

// Tests that a new database is created and initialized successfully.
#[test]
fn init_new() {
    let db = new_db();
    let max_bytes = 10 * 1024 * 1024;
    let store = make_store(
        std::slice::from_ref(&db),
        max_bytes,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);
    assert_eq!(store.max_size(), max_bytes);
    assert_eq!(store.max_file_size(), SQL_BACKEND_MIN_FILE_SIZE_LIMIT);
}

// Tests initialization when max_bytes is zero. This should trigger automatic
// sizing based on available disk space.
#[test]
fn init_with_zero_max_bytes() {
    let db = new_db();
    let store = make_store(
        std::slice::from_ref(&db),
        0,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);
    // The C++ values come from the free disk space. The fake reports a fixed
    // value, and the test checks only that there is one.
    assert!(store.max_size() > 0);
    assert!(store.max_file_size() > 0);
}

// Tests that an existing, valid database can be opened and initialized.
#[test]
fn init_existing() {
    let db = new_db();
    {
        let store = create_and_init_store(&db);
        drop(store);
    }
    // Create a new store on the same database, which should open it.
    let store = make_store(
        std::slice::from_ref(&db),
        DEFAULT_MAX_BYTES,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);
}

#[test]
fn reduce_uma() {
    let histograms = Histograms::default();
    let store = make_store(
        std::slice::from_ref(&new_db()),
        DEFAULT_MAX_BYTES,
        features_with(&[("SqlDiskCacheReduceUma", "true")]),
        histograms.clone(),
    );
    assert_eq!(init(&store), Error::Ok);

    assert_eq!(
        histograms.total("Net.SqlDiskCache.Backend.Initialize.SuccessTime"),
        0
    );
    assert_eq!(
        histograms.total("Net.SqlDiskCache.Backend.Initialize.Result"),
        0
    );
}

#[test]
fn serial_initialize() {
    // Use multiple shards to test serial initialization of shards.
    let dbs: Vec<MemoryDbHandle> = (0..3).map(|_| new_db()).collect();
    let store = make_store(
        &dbs,
        DEFAULT_MAX_BYTES,
        features_with(&[("SqlDiskCacheSerialInitialize", "true")]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);
}

#[test]
fn serial_initialize_shard_failure() {
    // Use multiple shards to test serial initialization of shards.
    let dbs: Vec<MemoryDbHandle> = (0..3).map(|_| new_db()).collect();
    let store = make_store(
        &dbs,
        DEFAULT_MAX_BYTES,
        features_with(&[("SqlDiskCacheSerialInitialize", "true")]),
        Histograms::default(),
    );
    // Fail the second shard.
    store.set_simulate_db_shard_failure_for_testing(1, true);
    assert_eq!(init(&store), Error::FailedForTesting);
}

#[test]
fn max_file_size_calculation() {
    let large_max_bytes = 100 * 1024 * 1024;
    let db = new_db();
    let store = make_store(
        std::slice::from_ref(&db),
        large_max_bytes,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);
    assert_eq!(store.max_size(), large_max_bytes);
    assert_eq!(
        store.max_file_size(),
        large_max_bytes / i64::from(SQL_BACKEND_MAX_FILE_RATIO_DENOMINATOR)
    );
    drop(store);

    let small_max_bytes = 20 * 1024 * 1024;
    let store = make_store(
        std::slice::from_ref(&db),
        small_max_bytes,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);
    assert_eq!(store.max_size(), small_max_bytes);
    assert_eq!(store.max_file_size(), SQL_BACKEND_MIN_FILE_SIZE_LIMIT);
}

#[test]
fn create_entry() {
    let db = new_db();
    let store = create_and_init_store(&db);
    assert_eq!(store.get_entry_count(), 0);
    assert_eq!(store.get_size_of_all_entries(), 0);

    let key = make_key("my-key");
    let result = sync_create_entry(&store, &key);

    let info = result.expect("create entry succeeds");
    assert!(!info.opened);
    assert_eq!(info.body_end, 0);
    assert!(info.head.is_none());

    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(
        store.get_size_of_all_entries(),
        i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE) + key.string().len() as i64
    );

    assert_eq!(db.borrow().count_resources_table(), 1);
}

#[test]
fn create_entry_already_exists() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("my-key");

    // Create the entry for the first time.
    assert!(sync_create_entry(&store, &key).is_ok());
    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(store.get_size_of_all_entries(), size_of_key("my-key"));

    // Attempt to create it again.
    let second_result = sync_create_entry(&store, &key);
    assert_eq!(second_result.err(), Some(Error::AlreadyExists));

    // The counts should not have changed.
    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(store.get_size_of_all_entries(), size_of_key("my-key"));

    assert_eq!(db.borrow().count_resources_table(), 1);
}

#[test]
fn open_entry_success() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("my-key");

    let created_res_id = create_entry_and_get_res_id(&store, &key);

    let info = sync_open_entry(&store, &key).expect("open entry succeeds");
    assert_eq!(info.res_id, created_res_id);
    assert!(info.opened);
    assert_eq!(info.body_end, 0);
    let head = info.head.expect("an opened entry has its head");
    assert_eq!(head.size(), 0);

    // Opening an entry should not change the store's stats.
    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(store.get_size_of_all_entries(), size_of_key("my-key"));
}

#[test]
fn open_entry_not_found() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("non-existent-key");

    let result = sync_open_entry(&store, &key);
    assert_eq!(result.err(), Some(Error::NotFound));
}

#[test]
fn open_or_create_entry_creates_new() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("new-key");

    let info = sync_open_or_create_entry(&store, &key).expect("open or create succeeds");
    assert!(!info.opened, "should be like a created entry");
    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(store.get_size_of_all_entries(), size_of_key("new-key"));
}

#[test]
fn open_or_create_entry_opens_existing() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("existing-key");

    // Create an entry first.
    let created_res_id = create_entry_and_get_res_id(&store, &key);

    // Now, open it with OpenOrCreateEntry.
    let info = sync_open_or_create_entry(&store, &key).expect("open or create succeeds");
    assert_eq!(info.res_id, created_res_id);
    assert!(info.opened, "should be like an opened entry");

    // Stats should not have changed from the initial creation.
    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(store.get_size_of_all_entries(), size_of_key("existing-key"));
}

#[test]
fn doom_entry_success() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key_to_doom = make_key("key-to-doom");
    let key_to_keep = make_key("key-to-keep");
    let size_to_doom = size_of_key("key-to-doom");
    let size_to_keep = size_of_key("key-to-keep");

    // Create two entries.
    let res_id_to_doom = create_entry_and_get_res_id(&store, &key_to_doom);
    let res_id_to_keep = create_entry_and_get_res_id(&store, &key_to_keep);

    assert_eq!(store.get_entry_count(), 2);
    assert_eq!(store.get_size_of_all_entries(), size_to_doom + size_to_keep);

    // Doom one of the entries.
    assert_eq!(
        sync_doom_entry(&store, &key_to_doom, res_id_to_doom),
        Error::Ok
    );

    // Verify that the entry count and size are updated, reflecting that one entry
    // was logically removed.
    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(store.get_size_of_all_entries(), size_to_keep);

    // Verify the doomed entry can no longer be opened.
    assert_eq!(
        sync_open_entry(&store, &key_to_doom).err(),
        Some(Error::NotFound)
    );

    // Verify the other entry can still be opened.
    let open_kept_result = sync_open_entry(&store, &key_to_keep).expect("the kept entry opens");
    assert_eq!(open_kept_result.res_id, res_id_to_keep);

    // Verify the doomed entry still exists in the table but is marked as doomed,
    // and the other entry is unaffected.
    let db_ref = db.borrow();
    assert_eq!(db_ref.count_resources_table(), 2);
    assert_eq!(db_ref.count_doomed_resources_table("key-to-doom"), 1);
    assert_eq!(db_ref.count_doomed_resources_table("key-to-keep"), 0);
}

#[test]
fn doom_entry_fails_not_found() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("non-existent-key");

    assert_eq!(store.get_entry_count(), 0);

    // Attempt to doom an entry that doesn't exist.
    let result = sync_doom_entry(&store, &key, SqlPersistentStoreResId(123));
    assert_eq!(result, Error::NotFound);

    // Verify that the counts remain unchanged.
    assert_eq!(store.get_entry_count(), 0);
    assert_eq!(store.get_size_of_all_entries(), 0);
}

#[test]
fn doom_entry_fails_wrong_res_id() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key1 = make_key("key1");
    let key2 = make_key("key2");
    let size1 = size_of_key("key1");
    let size2 = size_of_key("key2");

    // Create two entries.
    let res_id1 = create_entry_and_get_res_id(&store, &key1);
    let res_id2 = create_entry_and_get_res_id(&store, &key2);
    assert_eq!(store.get_entry_count(), 2);

    // Attempt to doom key1 with an incorrect res_id.
    assert_eq!(
        sync_doom_entry(&store, &key1, SqlPersistentStoreResId(res_id2.value() + 1)),
        Error::NotFound
    );

    // Verify that the counts remain unchanged and both entries can still be
    // opened.
    assert_eq!(store.get_entry_count(), 2);
    assert_eq!(store.get_size_of_all_entries(), size1 + size2);

    let open_result1 = sync_open_entry(&store, &key1).expect("entry 1 opens");
    assert_eq!(open_result1.res_id, res_id1);

    let open_result2 = sync_open_entry(&store, &key2).expect("entry 2 opens");
    assert_eq!(open_result2.res_id, res_id2);
}

#[test]
fn delete_doomed_entry_success() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("my-key");

    // Create and doom an entry.
    let res_id = create_entry_and_get_res_id(&store, &key);
    assert_eq!(sync_doom_entry(&store, &key, res_id), Error::Ok);

    assert_eq!(store.get_entry_count(), 0);
    assert_eq!(db.borrow().count_resources_table(), 1);

    assert_eq!(sync_delete_doomed_entry(&store, &key, res_id), Error::Ok);
    assert_eq!(db.borrow().count_resources_table(), 0);
}

#[test]
fn delete_doomed_entry_deletes_blobs() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    let data: &[u8] = b"some data";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, data, false);
    check_blob_data(&db, res_id, &[(0, data)]);
    assert_eq!(
        store.get_size_of_all_entries(),
        i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE) + key.string().len() as i64 + data.len() as i64
    );

    // DoomEntry updates the total size of the cache.
    assert_eq!(sync_doom_entry(&store, &key, res_id), Error::Ok);
    assert_eq!(store.get_size_of_all_entries(), 0);
    assert_eq!(sync_delete_doomed_entry(&store, &key, res_id), Error::Ok);
    check_blob_data(&db, res_id, &[]);
}

#[test]
fn delete_doomed_entry_fails_on_live_entry() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("my-key");

    let res_id = create_entry_and_get_res_id(&store, &key);
    assert_eq!(store.get_entry_count(), 1);

    let result = sync_delete_doomed_entry(&store, &key, res_id);
    assert_eq!(result, Error::NotFound);

    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(db.borrow().count_resources_table(), 1);
}

#[test]
fn delete_live_entry_success() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key_to_delete = make_key("key-to-delete");
    let key_to_keep = make_key("key-to-keep");
    let size_to_delete = size_of_key("key-to-delete");
    let size_to_keep = size_of_key("key-to-keep");

    assert!(sync_create_entry(&store, &key_to_delete).is_ok());
    let res_id_to_keep = create_entry_and_get_res_id(&store, &key_to_keep);
    assert_eq!(store.get_entry_count(), 2);
    assert_eq!(
        store.get_size_of_all_entries(),
        size_to_delete + size_to_keep
    );

    assert_eq!(sync_delete_live_entry(&store, &key_to_delete), Error::Ok);

    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(store.get_size_of_all_entries(), size_to_keep);

    assert_eq!(
        sync_open_entry(&store, &key_to_delete).err(),
        Some(Error::NotFound)
    );

    let open_kept_result = sync_open_entry(&store, &key_to_keep).expect("the kept entry opens");
    assert_eq!(open_kept_result.res_id, res_id_to_keep);

    assert_eq!(db.borrow().count_resources_table(), 1);
}

#[test]
fn delete_live_entry_deletes_blobs() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    let data: &[u8] = b"some data";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, data, false);
    check_blob_data(&db, res_id, &[(0, data)]);
    assert_eq!(sync_delete_live_entry(&store, &key), Error::Ok);
    check_blob_data(&db, res_id, &[]);
}

#[test]
fn delete_live_entry_fails_not_found() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("non-existent-key");

    assert_eq!(store.get_entry_count(), 0);

    let result = sync_delete_live_entry(&store, &key);
    assert_eq!(result, Error::NotFound);
}

#[test]
fn delete_live_entry_fails_on_doomed_entry() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let doomed_key = make_key("doomed-key");
    let live_key = make_key("live-key");
    let live_key_size = size_of_key("live-key");

    let doomed_res_id = create_entry_and_get_res_id(&store, &doomed_key);
    assert!(sync_create_entry(&store, &live_key).is_ok());
    assert_eq!(
        sync_doom_entry(&store, &doomed_key, doomed_res_id),
        Error::Ok
    );

    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(store.get_size_of_all_entries(), live_key_size);

    let result = sync_delete_live_entry(&store, &doomed_key);
    assert_eq!(result, Error::NotFound);
    assert_eq!(store.get_entry_count(), 1);

    assert!(sync_open_entry(&store, &live_key).is_ok());
    let db_ref = db.borrow();
    assert_eq!(db_ref.count_resources_table(), 2);
    assert_eq!(db_ref.count_doomed_resources_table("doomed-key"), 1);
    assert_eq!(db_ref.count_doomed_resources_table("live-key"), 0);
}

#[test]
fn delete_live_entry_non_existent_with_index() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("my-key");
    create_entry_and_get_res_id(&store, &key);

    assert!(sync_load_in_memory_index(&store));

    let non_existent_key = make_key("non-existent-key");
    let error = run_sync(|callback| store.delete_live_entry(&non_existent_key, callback));
    assert_eq!(error, Error::NotFound);
}

#[test]
fn delete_all_entries_non_empty() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key1 = make_key("key1");
    let key2 = make_key("key2");
    let expected_size = size_of_key("key1") + size_of_key("key2");

    assert!(sync_create_entry(&store, &key1).is_ok());
    assert!(sync_create_entry(&store, &key2).is_ok());
    assert_eq!(store.get_entry_count(), 2);
    assert_eq!(store.get_size_of_all_entries(), expected_size);
    assert_eq!(db.borrow().count_resources_table(), 2);

    assert_eq!(sync_delete_all_entries(&store), Error::Ok);

    assert_eq!(store.get_entry_count(), 0);
    assert_eq!(store.get_size_of_all_entries(), 0);
    assert_eq!(db.borrow().count_resources_table(), 0);

    assert_eq!(sync_open_entry(&store, &key1).err(), Some(Error::NotFound));
}

#[test]
fn delete_all_entries_deletes_blobs() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key1 = make_key("key1");
    let res_id1 = create_entry_and_get_res_id(&store, &key1);
    let data1: &[u8] = b"data1";
    write_data_and_assert_success(&store, &key1, res_id1, 0, 0, data1, false);
    let key2 = make_key("key2");
    let res_id2 = create_entry_and_get_res_id(&store, &key2);
    let data2: &[u8] = b"data2";
    write_data_and_assert_success(&store, &key2, res_id2, 0, 0, data2, false);
    check_blob_data(&db, res_id1, &[(0, data1)]);
    check_blob_data(&db, res_id2, &[(0, data2)]);
    assert_eq!(sync_delete_all_entries(&store), Error::Ok);
    check_blob_data(&db, res_id1, &[]);
    check_blob_data(&db, res_id2, &[]);
}

#[test]
fn delete_all_entries_empty() {
    let db = new_db();
    let store = create_and_init_store(&db);
    assert_eq!(store.get_entry_count(), 0);
    assert_eq!(store.get_size_of_all_entries(), 0);

    assert_eq!(sync_delete_all_entries(&store), Error::Ok);

    assert_eq!(store.get_entry_count(), 0);
    assert_eq!(store.get_size_of_all_entries(), 0);
}

/// `WriteEntryData` of the fixture: writes `data` at `offset`, and returns the
/// error of the store.
fn sync_write_entry_data(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    old_body_end: i64,
    offset: i64,
    data: &[u8],
    truncate: bool,
) -> Error {
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(data.to_vec()));
    let size = i32::try_from(data.len()).unwrap_or(i32::MAX);
    let write = EntryWriteBuffer::new(Some(buffer), size, offset);
    run_sync(|callback| {
        store.write_entry_data(
            key,
            &ResIdOrTime::ResId(res_id),
            old_body_end,
            write,
            truncate,
            false,
            false,
            0,
            callback,
        )
    })
    .err()
    .unwrap_or(Error::Ok)
}

/// `WriteDataAndAssertSuccess` of the fixture.
fn write_data_and_assert_success(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    old_body_end: i64,
    offset: i64,
    data: &[u8],
    truncate: bool,
) {
    assert_eq!(
        sync_write_entry_data(store, key, res_id, old_body_end, offset, data, truncate),
        Error::Ok
    );
}

/// `CheckBlobData` of the fixture: the blobs of the entry, as (start, data).
fn check_blob_data(db: &MemoryDbHandle, res_id: ResId, expected: &[(i64, &[u8])]) {
    let db = db.borrow();
    let actual: Vec<(i64, Vec<u8>)> = db
        .index_of(res_id)
        .map(|index| {
            db.rows[index]
                .blobs
                .iter()
                .map(|(start, blob)| (*start, blob.clone()))
                .collect()
        })
        .unwrap_or_default();
    let expected: Vec<(i64, Vec<u8>)> = expected
        .iter()
        .map(|(start, blob)| (*start, blob.to_vec()))
        .collect();
    assert_eq!(actual, expected);
}

/// A store on `db` with the given histograms and features, initialized.
fn store_on(
    db: &MemoryDbHandle,
    histograms: Histograms,
    features: FeatureList,
) -> Rc<SqlPersistentStore> {
    let store = make_store(
        std::slice::from_ref(db),
        DEFAULT_MAX_BYTES,
        features,
        histograms,
    );
    assert_eq!(init(&store), Error::Ok);
    store
}

/// `RunCleanupDoomedEntriesTest` of the fixture. `trigger` runs the cleanup on
/// the store that is opened again after the doomed entries were written.
fn run_cleanup_doomed_entries_test(
    params: &[(&str, &str)],
    trigger: impl FnOnce(&SqlPersistentStore),
) {
    let db = new_db();
    let store = store_on(&db, Histograms::default(), features_with(params));
    let key_to_doom1 = make_key("key-to-doom1");
    let key_to_doom2 = make_key("key-to-doom2");
    let key_to_doom_active = make_key("key-to-doom-active");
    let key_to_keep = make_key("key-to-keep");
    let _ = key_to_doom_active;

    let res_id_to_doom1 = create_entry_and_get_res_id(&store, &key_to_doom1);
    let res_id_to_doom2 = create_entry_and_get_res_id(&store, &key_to_doom2);
    let res_id_to_keep = create_entry_and_get_res_id(&store, &key_to_keep);
    assert_eq!(store.get_entry_count(), 3);

    let data1: &[u8] = b"doomed_data1";
    write_data_and_assert_success(&store, &key_to_doom1, res_id_to_doom1, 0, 0, data1, false);
    let data2: &[u8] = b"doomed_data2";
    write_data_and_assert_success(&store, &key_to_doom2, res_id_to_doom2, 0, 0, data2, false);
    let data3: &[u8] = b"keep-data";
    write_data_and_assert_success(&store, &key_to_keep, res_id_to_keep, 0, 0, data3, false);

    assert_eq!(
        sync_doom_entry(&store, &key_to_doom1, res_id_to_doom1),
        Error::Ok
    );
    assert_eq!(
        sync_doom_entry(&store, &key_to_doom2, res_id_to_doom2),
        Error::Ok
    );
    assert_eq!(store.get_entry_count(), 1);

    assert_eq!(db.borrow().count_resources_table(), 3);
    check_blob_data(&db, res_id_to_doom1, &[(0, data1)]);
    check_blob_data(&db, res_id_to_doom2, &[(0, data2)]);
    check_blob_data(&db, res_id_to_keep, &[(0, data3)]);

    // Reload the store, and the doomed entries are marked for deletion.
    drop(store);
    let histograms = Histograms::default();
    let store = store_on(&db, histograms.clone(), features_with(params));

    trigger(&store);
    assert_eq!(
        histograms.samples("Net.SqlDiskCache.DeleteDoomedEntriesCount"),
        vec![2]
    );

    assert_eq!(db.borrow().count_resources_table(), 1);
    check_blob_data(&db, res_id_to_doom1, &[]);
    check_blob_data(&db, res_id_to_doom2, &[]);
    check_blob_data(&db, res_id_to_keep, &[(0, data3)]);

    let open = sync_open_entry(&store, &key_to_keep);
    assert_eq!(open.map(|info| info.res_id).ok(), Some(res_id_to_keep));
}

/// Runs the cleanup of `store`, and returns what it reports, if it runs.
fn cleanup_doomed_entries(store: &SqlPersistentStore) -> Option<Error> {
    let slot = Rc::new(RefCell::new(None));
    let slot_for_callback = slot.clone();
    let ran = store.maybe_run_cleanup_doomed_entries(Box::new(move |error| {
        *slot_for_callback.borrow_mut() = Some(error);
    }));
    assert_eq!(ran, slot.borrow().is_some());
    let result = *slot.borrow();
    result
}

#[test]
fn maybe_run_cleanup_doomed_entries_after_load_in_memory_index() {
    run_cleanup_doomed_entries_test(&[], |store| {
        assert!(sync_load_in_memory_index(store));
        assert_eq!(cleanup_doomed_entries(store), Some(Error::Ok));
    });
}

#[test]
fn maybe_run_cleanup_doomed_entries_with_load_index_on_init_feature() {
    run_cleanup_doomed_entries_test(&[("SqlDiskCacheLoadIndexOnInit", "true")], |store| {
        assert_eq!(cleanup_doomed_entries(store), Some(Error::Ok));
    });
}

#[test]
fn maybe_run_cleanup_doomed_entries_multiple_shards() {
    // Three shards, one database each.
    let dbs = [new_db(), new_db(), new_db()];
    let store = make_store(
        &dbs,
        DEFAULT_MAX_BYTES,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);

    let key_to_doom1 = make_key("key-to-doom1");
    let shard1 = store.get_shard_id_for_hash(key_to_doom1.hash());
    // A key that belongs to another shard.
    let mut key_to_doom2 = make_key("2");
    for key_prefix in 2_u32.. {
        key_to_doom2 = make_key(&key_prefix.to_string());
        if store.get_shard_id_for_hash(key_to_doom2.hash()) != shard1 {
            break;
        }
    }

    let res_id1 = create_entry_and_get_res_id(&store, &key_to_doom1);
    assert_eq!(sync_doom_entry(&store, &key_to_doom1, res_id1), Error::Ok);
    let res_id2 = create_entry_and_get_res_id(&store, &key_to_doom2);
    assert_eq!(sync_doom_entry(&store, &key_to_doom2, res_id2), Error::Ok);

    // Reload the store, and the doomed entries are marked for deletion.
    drop(store);
    let store = make_store(
        &dbs,
        DEFAULT_MAX_BYTES,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);

    assert!(sync_load_in_memory_index(&store));
    assert_eq!(cleanup_doomed_entries(&store), Some(Error::Ok));
}

#[test]
fn maybe_run_cleanup_doomed_entries_no_deletion() {
    let db = new_db();
    let store = store_on(&db, Histograms::default(), features_with(&[]));

    // Scenario 1: no entries exist.
    assert_eq!(cleanup_doomed_entries(&store), None);
    assert_eq!(db.borrow().count_resources_table(), 0);

    // Scenario 2: all entries are not doomed.
    let key1 = make_key("key1");
    let key2 = make_key("key2");
    assert!(sync_create_entry(&store, &key1).is_ok());
    assert!(sync_create_entry(&store, &key2).is_ok());
    assert_eq!(db.borrow().count_resources_table(), 2);

    assert_eq!(cleanup_doomed_entries(&store), None);
    assert_eq!(db.borrow().count_resources_table(), 2);
}

/// A store on `db` with the given clock, initialized. The store is created
/// with the clock's features, and no histograms.
fn store_on_with_clock(db: &MemoryDbHandle, clock: &SharedClock) -> Rc<SqlPersistentStore> {
    let store = make_store_with_clock(
        std::slice::from_ref(db),
        DEFAULT_MAX_BYTES,
        features_with(&[]),
        Histograms::default(),
        clock.clone(),
    );
    assert_eq!(init(&store), Error::Ok);
    store
}

/// `CreateEntry()` of the fixture, which uses the time now.
fn create_entry_now(
    store: &SqlPersistentStore,
    clock: &SharedClock,
    key: &CacheEntryKey,
) -> EntryInfoOrError {
    let now = clock.time_now();
    run_sync(|callback| store.create_entry(key, now, callback))
}

/// `DeleteLiveEntriesBetween()` of the fixture.
fn sync_delete_live_entries_between(
    store: &SqlPersistentStore,
    initial_time: Time,
    end_time: Time,
    excluded: Vec<ResIdAndShardId>,
) -> Error {
    run_sync(|callback| {
        store.delete_live_entries_between(initial_time, end_time, excluded, callback)
    })
}

#[test]
fn delete_live_entries_between_one_entry() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let base_time = clock.time_now();
    clock.advance(TimeDelta::from_minutes(1));
    let key = make_key("key");
    assert!(create_entry_now(&store, &clock, &key).is_ok());
    clock.advance(TimeDelta::from_minutes(1));
    assert_eq!(
        sync_delete_live_entries_between(&store, base_time, clock.time_now(), Vec::new()),
        Error::Ok
    );
}

#[test]
fn delete_live_entries_between_empty_cache() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    assert_eq!(store.get_entry_count(), 0);
    assert_eq!(store.get_size_of_all_entries(), 0);

    assert_eq!(
        sync_delete_live_entries_between(&store, Time::default(), Time::MAX, Vec::new()),
        Error::Ok
    );

    assert_eq!(store.get_entry_count(), 0);
    assert_eq!(store.get_size_of_all_entries(), 0);
}

#[test]
fn delete_live_entries_between_no_matching_entries() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key1 = make_key("key1");

    clock.advance(TimeDelta::from_minutes(1));
    let time1 = clock.time_now();
    assert!(create_entry_now(&store, &clock, &key1).is_ok());

    assert_eq!(store.get_entry_count(), 1);
    let initial_total_size = store.get_size_of_all_entries();

    // Delete entries in a range that does not include key1.
    assert_eq!(
        sync_delete_live_entries_between(
            &store,
            time1 + TimeDelta::from_minutes(1),
            time1 + TimeDelta::from_minutes(2),
            Vec::new(),
        ),
        Error::Ok
    );

    assert_eq!(store.get_entry_count(), 1);
    assert_eq!(store.get_size_of_all_entries(), initial_total_size);
    assert!(sync_open_entry(&store, &key1).is_ok());
}

#[test]
fn delete_live_entries_between_deletes_blobs() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key1 = make_key("key1");
    let res_id1 = create_entry_now(&store, &clock, &key1)
        .map(|info| info.res_id)
        .unwrap_or_default();
    let data1: &[u8] = b"data1";
    write_data_and_assert_success(&store, &key1, res_id1, 0, 0, data1, false);
    clock.advance(TimeDelta::from_minutes(1));
    let time1 = clock.time_now();
    let key2 = make_key("key2");
    let res_id2 = create_entry_now(&store, &clock, &key2)
        .map(|info| info.res_id)
        .unwrap_or_default();
    let data2: &[u8] = b"data2";
    write_data_and_assert_success(&store, &key2, res_id2, 0, 0, data2, false);
    check_blob_data(&db, res_id1, &[(0, data1)]);
    check_blob_data(&db, res_id2, &[(0, data2)]);
    assert_eq!(
        sync_delete_live_entries_between(&store, time1, Time::MAX, Vec::new()),
        Error::Ok
    );
    check_blob_data(&db, res_id1, &[(0, data1)]); // Not deleted.
    check_blob_data(&db, res_id2, &[]); // Deleted.
}

#[test]
fn delete_live_entries_between() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key1 = make_key("key1");
    let key2 = make_key("key2-excluded");
    let key3 = make_key("key3");
    let key4 = make_key("key4-before");
    let key5 = make_key("key5-after");

    let base_time = clock.time_now();

    // Create entries with different last_used times.
    clock.advance(TimeDelta::from_minutes(1));
    assert!(create_entry_now(&store, &clock, &key1).is_ok());
    let time1 = clock.time_now();

    clock.advance(TimeDelta::from_minutes(1));
    let res_id2 = create_entry_now(&store, &clock, &key2)
        .map(|info| info.res_id)
        .unwrap_or_default();

    clock.advance(TimeDelta::from_minutes(1));
    assert!(create_entry_now(&store, &clock, &key3).is_ok());
    let time3 = clock.time_now();

    // Create key4, then set its last_used time to base_time, which is before time1.
    assert!(create_entry_now(&store, &clock, &key4).is_ok());
    db.borrow_mut().set_last_used(key4.string(), base_time);

    // Create key5, after time3.
    clock.advance(TimeDelta::from_minutes(1));
    assert!(create_entry_now(&store, &clock, &key5).is_ok());
    let time5 = clock.time_now();
    assert!(time5 > time3);

    assert_eq!(store.get_entry_count(), 5);
    let initial_total_size = store.get_size_of_all_entries();

    assert!(sync_load_in_memory_index(&store));
    for key in [&key1, &key2, &key3, &key4, &key5] {
        assert_eq!(
            store.get_index_state_for_hash(key.hash()),
            IndexState::HashFound
        );
    }

    // Delete the entries between time1 (inclusive) and time3 (exclusive). key2
    // is excluded. Expected to delete key1 only.
    let excluded = vec![ResIdAndShardId::new(
        res_id2,
        store.get_shard_id_for_hash(key2.hash()),
    )];
    assert_eq!(
        sync_delete_live_entries_between(&store, time1, time3, excluded),
        Error::Ok
    );
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashNotFound
    );
    for key in [&key2, &key3, &key4, &key5] {
        assert_eq!(
            store.get_index_state_for_hash(key.hash()),
            IndexState::HashFound
        );
    }

    assert_eq!(store.get_entry_count(), 4);
    assert_eq!(
        store.get_size_of_all_entries(),
        initial_total_size - (size_of_key("key1"))
    );

    // key1 is gone; the others are still there.
    let open_key1 = sync_open_entry(&store, &key1);
    assert_eq!(open_key1.err(), Some(Error::NotFound));
    for key in [&key2, &key3, &key4, &key5] {
        assert!(sync_open_entry(&store, key).is_ok());
    }
    assert_eq!(db.borrow().count_resources_table(), 4);
}

/// `UpdateEntryLastUsedByKey()` of the fixture.
fn sync_update_entry_last_used_by_key(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    last_used: Time,
) -> Error {
    run_sync(|callback| store.update_entry_last_used_by_key(key, last_used, callback))
}

#[test]
fn update_entry_last_used_by_key_success() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("my-key");

    let create_time = create_entry_now(&store, &clock, &key)
        .map(|info| info.last_used)
        .unwrap_or_default();

    // Open to verify the initial time.
    let open1 = sync_open_entry(&store, &key);
    assert_eq!(open1.map(|info| info.last_used).ok(), Some(create_time));

    // Advance the time and update.
    clock.advance(TimeDelta::from_minutes(5));
    let new_time = clock.time_now();
    assert_ne!(new_time, create_time);

    assert_eq!(
        sync_update_entry_last_used_by_key(&store, &key, new_time),
        Error::Ok
    );
    // Setting the same time succeeds too.
    assert_eq!(
        sync_update_entry_last_used_by_key(&store, &key, new_time),
        Error::Ok
    );

    // Open again to verify the updated time.
    let open2 = sync_open_entry(&store, &key);
    assert_eq!(open2.map(|info| info.last_used).ok(), Some(new_time));
}

#[test]
fn update_entry_last_used_by_key_on_non_existent_entry() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("non-existent-key");
    assert_eq!(
        sync_update_entry_last_used_by_key(&store, &key, clock.time_now()),
        Error::NotFound
    );
    assert_eq!(store.get_entry_count(), 0);
}

#[test]
fn update_entry_last_used_by_key_on_doomed_entry() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("doomed-key");

    // Create and then doom the entry.
    let res_id = create_entry_now(&store, &clock, &key)
        .map(|info| info.res_id)
        .unwrap_or_default();
    assert_eq!(sync_doom_entry(&store, &key, res_id), Error::Ok);

    // An update of a doomed entry fails as if the entry were not found.
    assert_eq!(
        sync_update_entry_last_used_by_key(&store, &key, clock.time_now()),
        Error::NotFound
    );
}

#[test]
fn update_entry_last_used_by_key_non_existent_with_index() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("my-key");
    assert!(create_entry_now(&store, &clock, &key).is_ok());

    // Load the index.
    assert!(sync_load_in_memory_index(&store));

    // With the index loaded, a missing key gives kNotFound at once.
    let non_existent = make_key("non-existent-key");
    assert_eq!(
        sync_update_entry_last_used_by_key(&store, &non_existent, clock.time_now()),
        Error::NotFound
    );
}

/// The parameters of `SqlPersistentStoreWriteEntryTest` without WAL mode, as
/// (has_hints, has_body, has_head). The fake has no WAL mode, so the WAL
/// parameter gives the same results and is not repeated.
const WRITE_ENTRY_PARAMS: [(bool, bool, bool); 8] = [
    (false, false, false),
    (false, false, true),
    (false, true, false),
    (false, true, true),
    (true, false, false),
    (true, false, true),
    (true, true, false),
    (true, true, true),
];

/// `SetupBody` of the fixture: the old body end, the write buffer, the
/// expected body end and the body data.
fn setup_body(has_body: bool) -> (Option<i64>, EntryWriteBuffer, i64, Vec<u8>) {
    if !has_body {
        return (None, EntryWriteBuffer::new(None, 0, 0), 0, Vec::new());
    }
    let body = b"body_data".to_vec();
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(body.clone()));
    let size = i32::try_from(body.len()).unwrap_or(i32::MAX);
    (
        Some(0),
        EntryWriteBuffer::new(Some(buffer), size, 0),
        i64::try_from(body.len()).unwrap_or(i64::MAX),
        body,
    )
}

/// `SetupHeader` of the fixture: the head buffer, the size delta and the data.
fn setup_header(has_head: bool) -> (Option<Rc<dyn IOBuffer>>, i64, Vec<u8>) {
    if !has_head {
        return (None, 0, Vec::new());
    }
    let head = b"head_data".to_vec();
    let delta = i64::try_from(head.len()).unwrap_or(i64::MAX);
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(head.clone()));
    (Some(buffer), delta, head)
}

/// `SetupHints` of the fixture.
fn setup_hints(has_hints: bool) -> Option<MemoryEntryDataHints> {
    has_hints.then_some(MemoryEntryDataHints(42))
}

/// `GetResourceEntryDetails` of the fixture: the columns of the row of `key`.
#[derive(Debug, PartialEq)]
struct ResourceEntryDetails {
    last_used: Time,
    bytes_usage: i64,
    head_data: Vec<u8>,
    body_end: i64,
    doomed: bool,
}

fn resource_entry_details(db: &MemoryDbHandle, key: &str) -> Option<ResourceEntryDetails> {
    let db = db.borrow();
    db.rows
        .iter()
        .find(|row| row.key == key)
        .map(|row| ResourceEntryDetails {
            last_used: row.last_used,
            bytes_usage: row.bytes_usage(),
            head_data: row.head.clone(),
            body_end: row.body_end,
            doomed: row.doomed,
        })
}

/// `GetResourceHints` of the fixture: the `hints` column of the row of `key`.
fn resource_hints(db: &MemoryDbHandle, key: &str) -> Option<u8> {
    let db = db.borrow();
    db.rows
        .iter()
        .find(|row| row.key == key)
        .map(|row| row.hints)
}

/// `WriteEntryDataAndMetadata` of the fixture, with the result of the store.
#[allow(clippy::too_many_arguments)]
fn sync_write_entry_data_and_metadata(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: Option<ResId>,
    old_body_end: Option<i64>,
    buffer: EntryWriteBuffer,
    last_used: Time,
    hints: Option<MemoryEntryDataHints>,
    head: Option<Rc<dyn IOBuffer>>,
    header_size_delta: i64,
    doomed_new_entry: bool,
) -> ResIdOrError {
    run_sync(|callback| {
        store.write_entry_data_and_metadata(
            key,
            res_id,
            old_body_end,
            buffer,
            last_used,
            hints,
            head,
            header_size_delta,
            doomed_new_entry,
            callback,
        )
    })
}

#[test]
fn write_entry_data_and_metadata_success() {
    for (has_hints, has_body, has_head) in WRITE_ENTRY_PARAMS {
        let db = new_db();
        let clock = SharedClock::new();
        let store = store_on_with_clock(&db, &clock);
        let key = make_key("my-key");
        let res_id = create_entry_and_get_res_id(&store, &key);
        let (old_body_end, write_buffer, expected_body_end, body_data) = setup_body(has_body);
        let (head_buffer, header_size_delta, head_data) = setup_header(has_head);
        let hints = setup_hints(has_hints);
        let time = clock.time_now();

        let result = sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id),
            old_body_end,
            write_buffer,
            time,
            hints,
            head_buffer,
            header_size_delta,
            false,
        );
        assert!(result.is_ok(), "{has_hints} {has_body} {has_head}");

        let details = resource_entry_details(&db, key.string());
        let details = details.expect("the entry exists");
        assert_eq!(details.last_used, time);
        assert_eq!(
            details.bytes_usage,
            i64::try_from(key.string().len()).unwrap_or(0)
                + i64::try_from(body_data.len()).unwrap_or(0)
                + i64::try_from(head_data.len()).unwrap_or(0)
        );
        assert_eq!(details.head_data, head_data);
        assert_eq!(details.body_end, expected_body_end);
        if has_body {
            check_blob_data(&db, res_id, &[(0, &body_data)]);
        } else {
            check_blob_data(&db, res_id, &[]);
        }
        assert_eq!(
            resource_hints(&db, key.string()),
            Some(hints.map_or(0, |hints| hints.value()))
        );
        assert_eq!(
            store.get_size_of_all_entries(),
            size_of_key(key.string())
                + i64::try_from(body_data.len()).unwrap_or(0)
                + i64::try_from(head_data.len()).unwrap_or(0)
        );
    }
}

#[test]
fn write_entry_data_and_metadata_success_create_new() {
    for (has_hints, has_body, has_head) in WRITE_ENTRY_PARAMS {
        let db = new_db();
        let clock = SharedClock::new();
        let store = store_on_with_clock(&db, &clock);
        let key = make_key("my-key");
        let (old_body_end, write_buffer, expected_body_end, body_data) = setup_body(has_body);
        let (head_buffer, header_size_delta, head_data) = setup_header(has_head);
        let hints = setup_hints(has_hints);
        let time = clock.time_now();

        // No res_id: a new entry is created.
        let result = sync_write_entry_data_and_metadata(
            &store,
            &key,
            None,
            old_body_end,
            write_buffer,
            time,
            hints,
            head_buffer,
            header_size_delta,
            false,
        );
        let res_id = result.expect("the entry is created");
        assert_eq!(store.get_entry_count(), 1);

        let details = resource_entry_details(&db, key.string()).expect("the entry exists");
        assert_eq!(details.last_used, time);
        assert_eq!(
            details.bytes_usage,
            i64::try_from(key.string().len()).unwrap_or(0)
                + i64::try_from(body_data.len()).unwrap_or(0)
                + i64::try_from(head_data.len()).unwrap_or(0)
        );
        assert_eq!(details.head_data, head_data);
        assert_eq!(details.body_end, expected_body_end);
        if has_body {
            check_blob_data(&db, res_id, &[(0, &body_data)]);
        } else {
            check_blob_data(&db, res_id, &[]);
        }
        assert_eq!(
            resource_hints(&db, key.string()),
            Some(hints.map_or(0, |hints| hints.value()))
        );
        assert_eq!(
            store.get_size_of_all_entries(),
            size_of_key(key.string())
                + i64::try_from(body_data.len()).unwrap_or(0)
                + i64::try_from(head_data.len()).unwrap_or(0)
        );
    }
}

#[test]
fn write_entry_data_and_metadata_success_create_new_doomed() {
    for (has_hints, has_body, has_head) in WRITE_ENTRY_PARAMS {
        let db = new_db();
        let clock = SharedClock::new();
        let store = store_on_with_clock(&db, &clock);
        let key = make_key("my-key");
        let (old_body_end, write_buffer, expected_body_end, body_data) = setup_body(has_body);
        let (head_buffer, header_size_delta, head_data) = setup_header(has_head);
        let hints = setup_hints(has_hints);
        let time = clock.time_now();

        let result = sync_write_entry_data_and_metadata(
            &store,
            &key,
            None,
            old_body_end,
            write_buffer,
            time,
            hints,
            head_buffer,
            header_size_delta,
            true,
        );
        let res_id = result.expect("the entry is created");

        // The entry count does not increase for a doomed entry.
        assert_eq!(store.get_entry_count(), 0);

        // The entry exists, and is doomed.
        let details = resource_entry_details(&db, key.string()).expect("the entry exists");
        assert!(details.doomed);
        assert_eq!(details.last_used, time);
        assert_eq!(details.head_data, head_data);
        assert_eq!(details.body_end, expected_body_end);
        if has_body {
            check_blob_data(&db, res_id, &[(0, &body_data)]);
        } else {
            check_blob_data(&db, res_id, &[]);
        }

        // A doomed entry takes no size in the store.
        assert_eq!(store.get_size_of_all_entries(), 0);
        // OpenEntry fails.
        assert_eq!(sync_open_entry(&store, &key).err(), Some(Error::NotFound));
    }
}

#[test]
fn write_entry_data_and_metadata_non_existent_entry() {
    for (has_hints, has_body, has_head) in WRITE_ENTRY_PARAMS {
        let db = new_db();
        let clock = SharedClock::new();
        let store = store_on_with_clock(&db, &clock);
        let key = make_key("non-existent");
        let res_id = SqlPersistentStoreResId(123);
        let (old_body_end, write_buffer, _, _) = setup_body(has_body);
        let (head_buffer, header_size_delta, _) = setup_header(has_head);
        let hints = setup_hints(has_hints);
        let result = sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id),
            old_body_end,
            write_buffer,
            clock.time_now(),
            hints,
            head_buffer,
            header_size_delta,
            false,
        );
        assert_eq!(result.err(), Some(Error::NotFound));
    }
}

#[test]
fn write_entry_data_and_metadata_doomed_entry() {
    for (has_hints, has_body, has_head) in WRITE_ENTRY_PARAMS {
        let db = new_db();
        let clock = SharedClock::new();
        let store = store_on_with_clock(&db, &clock);
        let key = make_key("doomed");
        let res_id = create_entry_and_get_res_id(&store, &key);
        assert_eq!(sync_doom_entry(&store, &key, res_id), Error::Ok);
        let (old_body_end, write_buffer, _, _) = setup_body(has_body);
        let (head_buffer, header_size_delta, _) = setup_header(has_head);
        let hints = setup_hints(has_hints);
        let result = sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id),
            old_body_end,
            write_buffer,
            clock.time_now(),
            hints,
            head_buffer,
            header_size_delta,
            false,
        );
        assert_eq!(result.err(), Some(Error::NotFound));
    }
}

/// `HeaderChangeTest` of the fixture. Runs only with a head, as the C++ test
/// skips the others.
fn header_change_test(initial_header: &[u8], new_header: &[u8]) {
    for (has_hints, has_body, has_head) in WRITE_ENTRY_PARAMS {
        if !has_head {
            continue;
        }
        let db = new_db();
        let clock = SharedClock::new();
        let store = store_on_with_clock(&db, &clock);
        let key = make_key("key");
        let res_id = create_entry_and_get_res_id(&store, &key);
        let initial_time = clock.time_now();

        // Initial header.
        let initial_buffer: Rc<dyn IOBuffer> =
            Rc::new(StringIOBuffer::new(initial_header.to_vec()));
        let result = sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id),
            None,
            EntryWriteBuffer::new(None, 0, 0),
            initial_time,
            None,
            Some(initial_buffer),
            i64::try_from(initial_header.len()).unwrap_or(i64::MAX),
            false,
        );
        assert!(result.is_ok());
        assert_eq!(
            store.get_size_of_all_entries(),
            size_of_key(key.string()) + i64::try_from(initial_header.len()).unwrap_or(0)
        );

        // Replace the header.
        let new_head_buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(new_header.to_vec()));
        let (old_body_end, write_buffer, expected_body_end, body_data) = setup_body(has_body);
        let hints = setup_hints(has_hints);
        let new_time = initial_time + TimeDelta::from_secs(1);
        let delta = i64::try_from(new_header.len()).unwrap_or(0)
            - i64::try_from(initial_header.len()).unwrap_or(0);
        let result = sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id),
            old_body_end,
            write_buffer,
            new_time,
            hints,
            Some(new_head_buffer),
            delta,
            false,
        );
        assert!(result.is_ok());

        let details = resource_entry_details(&db, key.string()).expect("the entry exists");
        assert_eq!(details.last_used, new_time);
        assert_eq!(
            details.bytes_usage,
            i64::try_from(key.string().len()).unwrap_or(0)
                + i64::try_from(body_data.len()).unwrap_or(0)
                + i64::try_from(new_header.len()).unwrap_or(0)
        );
        assert_eq!(details.head_data, new_header);
        assert_eq!(details.body_end, expected_body_end);
        if has_body {
            check_blob_data(&db, res_id, &[(0, &body_data)]);
        } else {
            check_blob_data(&db, res_id, &[]);
        }
        assert_eq!(
            resource_hints(&db, key.string()),
            Some(hints.map_or(0, |hints| hints.value()))
        );
        assert_eq!(
            store.get_size_of_all_entries(),
            size_of_key(key.string())
                + i64::try_from(body_data.len()).unwrap_or(0)
                + i64::try_from(new_header.len()).unwrap_or(0)
        );
    }
}

#[test]
fn write_entry_data_and_metadata_header_replace() {
    header_change_test(b"initial", b"replace"); // Same length.
}

#[test]
fn write_entry_data_and_metadata_header_grow() {
    header_change_test(b"short", b"much_longer_header_data");
}

#[test]
fn write_entry_data_and_metadata_header_shrink() {
    header_change_test(b"much_longer_header_data", b"short");
}

#[test]
fn write_entry_data_and_metadata_body_end_mismatch_corruption_detected_and_rolled_back() {
    for (has_hints, has_body, has_head) in WRITE_ENTRY_PARAMS {
        if !has_body {
            continue;
        }
        let db = new_db();
        let clock = SharedClock::new();
        let histograms = Histograms::default();
        let store = make_store_with_clock(
            std::slice::from_ref(&db),
            DEFAULT_MAX_BYTES,
            features_with(&[]),
            histograms.clone(),
            clock.clone(),
        );
        assert_eq!(init(&store), Error::Ok);
        let key = make_key("key");
        let create_result = sync_create_entry(&store, &key);
        let create_result = create_result.expect("the entry is created");
        let res_id = create_result.res_id;
        let initial_last_used = create_result.last_used;

        // Write some initial data, so that body_end is not 0.
        let initial_data: &[u8] = b"initial";
        write_data_and_assert_success(&store, &key, res_id, 0, 0, initial_data, false);
        let initial_size = store.get_size_of_all_entries();
        let initial_entry_count = store.get_entry_count();

        // Corrupt the body_end in the resources table.
        db.borrow_mut().set_body_end(res_id, 0);

        // The correct old_body_end is passed, but the table says 0. The data
        // is appended, so that no blob is trimmed.
        let old_body_end = Some(i64::try_from(initial_data.len()).unwrap_or(0));
        let appended: &[u8] = b"data";
        let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(appended.to_vec()));
        let write_buffer = EntryWriteBuffer::new(
            Some(buffer),
            4,
            i64::try_from(initial_data.len()).unwrap_or(0),
        );
        let (head_buffer, header_size_delta, _) = setup_header(has_head);
        let hints = setup_hints(has_hints);
        let new_time = clock.time_now() + TimeDelta::from_secs(1);
        let result = sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id),
            old_body_end,
            write_buffer,
            new_time,
            hints,
            head_buffer,
            header_size_delta,
            false,
        );
        assert_eq!(result.err(), Some(Error::BodyEndMismatch));
        assert_eq!(
            histograms
                .samples("Net.SqlDiskCache.Backend.WriteEntryDataAndMetadata.ResultWithCorruption"),
            vec![Error::BodyEndMismatch as i64]
        );

        // The rollback leaves the store status as it was.
        assert_eq!(store.get_entry_count(), initial_entry_count);
        assert_eq!(store.get_size_of_all_entries(), initial_size);

        // The row is as it was before the write.
        let details = resource_entry_details(&db, key.string()).expect("the entry exists");
        assert_eq!(details.last_used, initial_last_used);
        assert_eq!(
            details.bytes_usage,
            i64::try_from(key.string().len() + initial_data.len()).unwrap_or(0)
        );
        assert!(details.head_data.is_empty());
    }
}

#[test]
fn write_entry_data_and_metadata_multiple_buffers() {
    for (has_hints, has_body, has_head) in WRITE_ENTRY_PARAMS {
        if !has_body {
            continue;
        }
        let db = new_db();
        let clock = SharedClock::new();
        let store = store_on_with_clock(&db, &clock);
        let key = make_key("key");
        let res_id = create_entry_and_get_res_id(&store, &key);
        let data1: &[u8] = b"body1 ";
        let data2: &[u8] = b"body2";
        let combined: Vec<u8> = [data1, data2].concat();

        // Two buffers, which together make the body.
        let write_buffer = EntryWriteBuffer {
            buffers: vec![
                Rc::new(StringIOBuffer::new(data1.to_vec())) as Rc<dyn IOBuffer>,
                Rc::new(StringIOBuffer::new(data2.to_vec())) as Rc<dyn IOBuffer>,
            ],
            size: i32::try_from(combined.len()).unwrap_or(i32::MAX),
            offset: 0,
        };
        let (head_buffer, header_size_delta, head_data) = setup_header(has_head);
        let hints = setup_hints(has_hints);
        let time = clock.time_now();
        let result = sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id),
            Some(0),
            write_buffer,
            time,
            hints,
            head_buffer,
            header_size_delta,
            false,
        );
        assert!(result.is_ok());

        let details = resource_entry_details(&db, key.string()).expect("the entry exists");
        assert_eq!(details.last_used, time);
        assert_eq!(
            details.bytes_usage,
            i64::try_from(key.string().len() + combined.len() + head_data.len()).unwrap_or(0)
        );
        assert_eq!(details.head_data, head_data);
        assert_eq!(details.body_end, i64::try_from(combined.len()).unwrap_or(0));
        check_blob_data(&db, res_id, &[(0, &combined)]);
        assert_eq!(
            resource_hints(&db, key.string()),
            Some(hints.map_or(0, |hints| hints.value()))
        );
    }
}

/// `ReadEntryData()` of the fixture.
#[allow(clippy::too_many_arguments)]
fn sync_read_entry_data(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    offset: i64,
    buffer: Rc<dyn IOBuffer>,
    buf_len: i32,
    body_end: i64,
    sparse_reading: bool,
) -> ReadResultOrError {
    run_sync(|callback| {
        store.read_entry_data(
            key,
            res_id,
            offset,
            buffer,
            buf_len,
            body_end,
            sparse_reading,
            callback,
        )
    })
}

/// `ReadAndVerifyData` of the fixture: reads into a new buffer, and checks the
/// bytes that the read reports.
#[allow(clippy::too_many_arguments)]
fn read_and_verify_data(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    offset: i64,
    buffer_len: i32,
    body_end: i64,
    sparse_reading: bool,
    expected: &[u8],
) {
    let read_buffer = Rc::new(FillOnceIOBuffer::new(
        usize::try_from(buffer_len).unwrap_or(0),
    ));
    let result = sync_read_entry_data(
        store,
        key,
        res_id,
        offset,
        read_buffer.clone(),
        buffer_len,
        body_end,
        sparse_reading,
    );
    let read = result.expect("the read succeeds");
    assert_eq!(read.read_bytes, i32::try_from(expected.len()).unwrap_or(0));
    let read_len = usize::try_from(read.read_bytes).unwrap_or(0);
    assert_eq!(read_buffer.span().get(..read_len), Some(expected));
}

/// `GetEntryAvailableRange()` of the fixture.
fn sync_get_entry_available_range(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    offset: i64,
    len: i32,
) -> RangeResult {
    run_sync(|callback| store.get_entry_available_range(key, res_id, offset, len, callback))
}

/// `VerifyBodyEndAndBytesUsage` of the fixture.
fn verify_body_end_and_bytes_usage(
    db: &MemoryDbHandle,
    key: &str,
    expected_body_end: i64,
    expected_bytes_usage: i64,
) {
    let details = resource_entry_details(db, key).expect("the entry exists");
    assert_eq!(details.body_end, expected_body_end);
    assert_eq!(details.bytes_usage, expected_bytes_usage);
}

#[test]
fn write_and_read_data() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    let data: &[u8] = b"hello world";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, data, false);
    assert_eq!(
        store.get_size_of_all_entries(),
        size_of_key(key.string()) + i64::try_from(data.len()).unwrap_or(0)
    );

    // Read the data back.
    let len = i32::try_from(data.len()).unwrap_or(0);
    read_and_verify_data(&store, &key, res_id, 0, len, len.into(), false, data);

    // The blob data in the table.
    check_blob_data(&db, res_id, &[(0, data)]);

    // The size values.
    let len64 = i64::try_from(data.len()).unwrap_or(0);
    verify_body_end_and_bytes_usage(&db, key.string(), len64, key.string().len() as i64 + len64);
}

/// `FillDataInRange()` of the fixture: writes `len` bytes of `fill` at `start`.
fn fill_data_in_range(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    old_body_end: i64,
    start: i64,
    len: usize,
    fill: u8,
) {
    let data = vec![fill; len];
    write_data_and_assert_success(store, key, res_id, old_body_end, start, &data, false);
}

/// A store with one entry, as the range tests start with.
fn store_with_one_entry() -> (MemoryDbHandle, Rc<SqlPersistentStore>, CacheEntryKey, ResId) {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    (db, store, key, res_id)
}

#[test]
fn sparse_read() {
    let (db, store, key, res_id) = store_with_one_entry();
    let data1: &[u8] = b"chunk1";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, data1, false);
    let data2: &[u8] = b"chunk2";
    let offset2: i64 = 10;
    let new_body_end = offset2 + i64::try_from(data2.len()).unwrap_or(0);
    let len_end = i32::try_from(new_body_end).unwrap_or(0);
    write_data_and_assert_success(
        &store,
        &key,
        res_id,
        i64::try_from(data1.len()).unwrap_or(0),
        offset2,
        data2,
        false,
    );

    // Read with zero-filling.
    let mut expected = b"chunk1".to_vec();
    expected.resize(usize::try_from(offset2).unwrap_or(0), 0);
    expected.extend_from_slice(b"chunk2");
    read_and_verify_data(
        &store,
        &key,
        res_id,
        0,
        len_end,
        new_body_end,
        false,
        &expected,
    );

    // A sparse read stops at the end of the first chunk, at the gap.
    read_and_verify_data(&store, &key, res_id, 0, len_end, new_body_end, true, data1);

    // A sparse read that extends into the gap stops there too.
    let len_1_plus = i32::try_from(data1.len() + 1).unwrap_or(0);
    read_and_verify_data(
        &store,
        &key,
        res_id,
        0,
        len_1_plus,
        new_body_end,
        true,
        data1,
    );

    // Read from the middle of chunk2.
    let read_offset = offset2 + 2;
    read_and_verify_data(
        &store,
        &key,
        res_id,
        read_offset,
        2,
        new_body_end,
        false,
        b"un",
    );

    // Read from the middle of chunk2, past the end of the data.
    read_and_verify_data(
        &store,
        &key,
        res_id,
        read_offset,
        20,
        new_body_end,
        false,
        b"unk2",
    );

    check_blob_data(&db, res_id, &[(0, data1), (offset2, data2)]);
}

#[test]
fn get_entry_available_range_no_data() {
    let (_db, store, key, res_id) = store_with_one_entry();
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 0, 100),
        RangeResult::from_range(0, 0)
    );
}

#[test]
fn get_entry_available_range_no_overlap() {
    let (_db, store, key, res_id) = store_with_one_entry();
    write_data_and_assert_success(&store, &key, res_id, 0, 100, b"some data", false);

    // Query before the data.
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 0, 50),
        RangeResult::from_range(0, 0)
    );
    // Query after the data.
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 200, 50),
        RangeResult::from_range(200, 0)
    );
}

#[test]
fn get_entry_available_range_full_overlap() {
    let (_db, store, key, res_id) = store_with_one_entry();
    fill_data_in_range(&store, &key, res_id, 0, 100, 100, b'a');
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 100, 100),
        RangeResult::from_range(100, 100)
    );
}

#[test]
fn get_entry_available_range_query_ends_in_data() {
    let (_db, store, key, res_id) = store_with_one_entry();
    fill_data_in_range(&store, &key, res_id, 0, 100, 100, b'a');
    // Query [50, 150), data [100, 200): overlap [100, 150).
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 50, 100),
        RangeResult::from_range(100, 50)
    );
}

#[test]
fn get_entry_available_range_query_starts_in_data() {
    let (_db, store, key, res_id) = store_with_one_entry();
    fill_data_in_range(&store, &key, res_id, 0, 100, 100, b'a');
    // Query [150, 250), data [100, 200): overlap [150, 200).
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 150, 100),
        RangeResult::from_range(150, 50)
    );
}

#[test]
fn get_entry_available_range_query_contains_data() {
    let (_db, store, key, res_id) = store_with_one_entry();
    fill_data_in_range(&store, &key, res_id, 0, 100, 100, b'a');
    // Query [50, 250), data [100, 200): overlap [100, 200).
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 50, 200),
        RangeResult::from_range(100, 100)
    );
}

#[test]
fn get_entry_available_range_contained() {
    let (_db, store, key, res_id) = store_with_one_entry();
    fill_data_in_range(&store, &key, res_id, 0, 50, 200, b'a');
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 100, 100),
        RangeResult::from_range(100, 100)
    );
}

#[test]
fn get_entry_available_range_contiguous_blobs() {
    let (_db, store, key, res_id) = store_with_one_entry();
    fill_data_in_range(&store, &key, res_id, 0, 100, 100, b'a');
    fill_data_in_range(&store, &key, res_id, 200, 200, 100, b'b');
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 100, 200),
        RangeResult::from_range(100, 200)
    );
}

#[test]
fn get_entry_available_range_non_contiguous_blobs() {
    let (_db, store, key, res_id) = store_with_one_entry();
    fill_data_in_range(&store, &key, res_id, 0, 100, 100, b'a');
    fill_data_in_range(&store, &key, res_id, 200, 300, 100, b'b');
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 100, 300),
        RangeResult::from_range(100, 100)
    );
}

#[test]
fn get_entry_available_range_multiple_blobs_stops_at_gap() {
    let (_db, store, key, res_id) = store_with_one_entry();
    // Three blobs: [100, 200), [200, 300) and [400, 500).
    fill_data_in_range(&store, &key, res_id, 0, 100, 100, b'a');
    fill_data_in_range(&store, &key, res_id, 200, 200, 100, b'a');
    fill_data_in_range(&store, &key, res_id, 300, 400, 100, b'a');
    // Query [150, 450): the run [150, 300) is available, and then the gap.
    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id, 150, 300),
        RangeResult::from_range(150, 150)
    );
}

#[test]
fn write_entry_data_invalid_argument() {
    let (_db, store, key, res_id) = store_with_one_entry();
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(b"data".to_vec()));
    let buf_len = 4;
    let write = |old_body_end: i64, buffer: Option<Rc<dyn IOBuffer>>, size: i32, offset: i64| {
        let buffer = EntryWriteBuffer::new(buffer, size, offset);
        run_sync(|callback| {
            store.write_entry_data(
                &key,
                &ResIdOrTime::ResId(res_id),
                old_body_end,
                buffer,
                false,
                false,
                false,
                0,
                callback,
            )
        })
        .err()
    };

    // A negative old_body_end.
    assert_eq!(
        write(-1, Some(buffer.clone()), buf_len, 0),
        Some(Error::InvalidArgument)
    );
    // A negative offset.
    assert_eq!(
        write(0, Some(buffer.clone()), buf_len, -1),
        Some(Error::InvalidArgument)
    );
    // An offset + buf_len overflow.
    assert_eq!(
        write(0, Some(buffer.clone()), buf_len, i64::MAX),
        Some(Error::InvalidArgument)
    );
    // A negative buf_len.
    assert_eq!(
        write(0, Some(buffer.clone()), -1, 0),
        Some(Error::InvalidArgument)
    );
    // A null buffer with a positive buf_len.
    assert_eq!(write(0, None, 1, 0), Some(Error::InvalidArgument));
    // A buf_len bigger than the buffer.
    assert_eq!(
        write(0, Some(buffer.clone()), buf_len + 1, 0),
        Some(Error::InvalidArgument)
    );
}

#[test]
fn read_entry_data_invalid_argument() {
    let (_db, store, key, res_id) = store_with_one_entry();
    let buffer: Rc<dyn IOBuffer> = Rc::new(IOBufferWithSize::new(10));
    let buf_len = buffer.size();
    // The C++ null buffer case is not here: `ReadEntryData` takes a buffer that
    // is not optional in Rust, so there is no such call to make.
    let read = |offset: i64, buf_len: i32| {
        sync_read_entry_data(
            &store,
            &key,
            res_id,
            offset,
            buffer.clone(),
            buf_len,
            10,
            false,
        )
        .err()
    };

    // A negative offset.
    assert_eq!(read(-1, buf_len), Some(Error::InvalidArgument));
    // A negative buf_len.
    assert_eq!(read(0, -1), Some(Error::InvalidArgument));
    // A buf_len bigger than the buffer.
    assert_eq!(read(0, buf_len + 1), Some(Error::InvalidArgument));
}

#[test]
fn overwrite_entry_data() {
    let (db, store, key, res_id) = store_with_one_entry();
    let initial: &[u8] = b"1234567890";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, initial, false);
    let overwrite: &[u8] = b"abc";
    write_data_and_assert_success(&store, &key, res_id, 10, 2, overwrite, false);

    // Size updates.
    let details = resource_entry_details(&db, key.string()).expect("the entry exists");
    assert_eq!(details.body_end, 10);
    assert_eq!(
        details.bytes_usage,
        key.string().len() as i64 + initial.len() as i64
    );

    // Read back and verify.
    read_and_verify_data(&store, &key, res_id, 0, 10, 10, false, b"12abc67890");

    // The blob data in the table.
    check_blob_data(&db, res_id, &[(0, b"12"), (2, b"abc"), (5, b"67890")]);
}

#[test]
fn append_entry_data() {
    let (db, store, key, res_id) = store_with_one_entry();
    let initial: &[u8] = b"initial";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, initial, false);
    let append: &[u8] = b"-appended";
    let new_body_end = (initial.len() + append.len()) as i64;
    write_data_and_assert_success(
        &store,
        &key,
        res_id,
        initial.len() as i64,
        initial.len() as i64,
        append,
        false,
    );

    // Read back and verify.
    read_and_verify_data(
        &store,
        &key,
        res_id,
        0,
        new_body_end as i32,
        new_body_end,
        false,
        b"initial-appended",
    );

    // The blob data in the table.
    check_blob_data(&db, res_id, &[(0, initial), (initial.len() as i64, append)]);

    // Size updates.
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        new_body_end,
        key.string().len() as i64 + new_body_end,
    );
}

#[test]
fn truncate_entry_data() {
    let (db, store, key, res_id) = store_with_one_entry();
    let initial: &[u8] = b"1234567890";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, initial, false);
    let truncate: &[u8] = b"abc";
    let new_body_end: i64 = 2 + truncate.len() as i64;
    write_data_and_assert_success(&store, &key, res_id, 10, 2, truncate, true);

    // Read back and verify.
    read_and_verify_data(
        &store,
        &key,
        res_id,
        0,
        new_body_end as i32,
        new_body_end,
        false,
        b"12abc",
    );

    // The blob data in the table.
    check_blob_data(&db, res_id, &[(0, b"12"), (2, b"abc")]);

    // Size updates.
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        new_body_end,
        key.string().len() as i64 + new_body_end,
    );
}

/// `WriteEntryData()` of the fixture with an explicit buffer, which may be
/// null.
fn sync_write_buffer(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    old_body_end: i64,
    write: EntryWriteBuffer,
    truncate: bool,
) -> Error {
    run_sync(|callback| {
        store.write_entry_data(
            key,
            &ResIdOrTime::ResId(res_id),
            old_body_end,
            write,
            truncate,
            false,
            false,
            0,
            callback,
        )
    })
    .err()
    .unwrap_or(Error::Ok)
}

/// `WriteAndVerifySingleByteBlobs()` of the fixture: writes one byte at a time,
/// then reads `content` back.
fn write_and_verify_single_byte_blobs(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    content: &[u8],
) {
    for (i, byte) in content.iter().enumerate() {
        let offset = i64::try_from(i).unwrap_or(0);
        write_data_and_assert_success(store, key, res_id, offset, offset, &[*byte], false);
    }
    let len = i64::try_from(content.len()).unwrap_or(0);
    read_and_verify_data(store, key, res_id, 0, len as i32, len, false, content);
}

#[test]
fn truncate_with_null_buffer() {
    let (db, store, key, res_id) = store_with_one_entry();
    let initial: &[u8] = b"1234567890";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, initial, false);
    verify_body_end_and_bytes_usage(&db, key.string(), 10, key.string().len() as i64 + 10);

    // Truncate to a smaller size with a null buffer.
    let truncate_offset: i64 = 5;
    assert_eq!(
        sync_write_buffer(
            &store,
            &key,
            res_id,
            10,
            EntryWriteBuffer::new(None, 0, truncate_offset),
            true,
        ),
        Error::Ok
    );

    read_and_verify_data(&store, &key, res_id, 0, 5, 5, false, b"12345");
    check_blob_data(&db, res_id, &[(0, b"12345")]);
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        truncate_offset,
        key.string().len() as i64 + truncate_offset,
    );
}

#[test]
fn truncate_overlapping_multiple_blobs() {
    let (db, store, key, res_id) = store_with_one_entry();
    write_and_verify_single_byte_blobs(&store, &key, res_id, b"01234");

    // Overwrite with a 2-byte truncating write in the middle.
    write_data_and_assert_success(&store, &key, res_id, 5, 1, b"XX", true);

    // The new body end is offset + length = 3.
    let new_body_end: i64 = 3;
    read_and_verify_data(&store, &key, res_id, 0, 3, 3, false, b"0XX");

    // "0" is kept, the blobs of "1" to "4" are gone, and "XX" is new.
    check_blob_data(&db, res_id, &[(0, b"0"), (1, b"XX")]);
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        new_body_end,
        key.string().len() as i64 + new_body_end,
    );
}

#[test]
fn truncate_multiple_blobs_with_zero_length_write() {
    let (db, store, key, res_id) = store_with_one_entry();
    write_and_verify_single_byte_blobs(&store, &key, res_id, b"01234");

    // Truncate at offset 2 with a zero-length write.
    assert_eq!(
        sync_write_buffer(
            &store,
            &key,
            res_id,
            5,
            EntryWriteBuffer::new(None, 0, 2),
            true,
        ),
        Error::Ok
    );

    // The new body end is the offset, 2.
    let new_body_end: i64 = 2;
    read_and_verify_data(&store, &key, res_id, 0, 2, 2, false, b"01");
    check_blob_data(&db, res_id, &[(0, b"0"), (1, b"1")]);
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        new_body_end,
        key.string().len() as i64 + new_body_end,
    );
}

#[test]
fn overwrite_multiple_blobs_without_truncate() {
    let (db, store, key, res_id) = store_with_one_entry();
    write_and_verify_single_byte_blobs(&store, &key, res_id, b"01234");

    // Overwrite with a 2-byte write in the middle, without truncating.
    write_data_and_assert_success(&store, &key, res_id, 5, 1, b"AB", false);

    // The body end stays 5.
    let new_body_end: i64 = 5;
    read_and_verify_data(&store, &key, res_id, 0, 5, 5, false, b"0AB34");
    check_blob_data(&db, res_id, &[(0, b"0"), (1, b"AB"), (3, b"3"), (4, b"4")]);
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        new_body_end,
        key.string().len() as i64 + new_body_end,
    );
}

#[test]
fn write_to_doomed_entry() {
    let (db, store, key, res_id) = store_with_one_entry();
    assert_eq!(sync_doom_entry(&store, &key, res_id), Error::Ok);
    let data: &[u8] = b"hello world";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, data, false);

    // A doomed entry takes no size in the store.
    assert_eq!(store.get_size_of_all_entries(), 0);
    check_blob_data(&db, res_id, &[(0, data)]);
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        data.len() as i64,
        key.string().len() as i64 + data.len() as i64,
    );
}

#[test]
fn write_entry_data_not_found() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("non-existent-key");
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(b"data".to_vec()));
    assert_eq!(
        sync_write_buffer(
            &store,
            &key,
            SqlPersistentStoreResId(100),
            0,
            EntryWriteBuffer::new(Some(buffer), 4, 0),
            false,
        ),
        Error::NotFound
    );
}

#[test]
fn write_entry_data_null_buffer_no_truncate() {
    let (db, store, key, res_id) = store_with_one_entry();
    let initial: &[u8] = b"1234567890";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, initial, false);
    check_blob_data(&db, res_id, &[(0, initial)]);
    let initial_body_end = initial.len() as i64;
    let initial_size = store.get_size_of_all_entries();

    // A null buffer without truncate is a no-op.
    assert_eq!(
        sync_write_buffer(
            &store,
            &key,
            res_id,
            initial_body_end,
            EntryWriteBuffer::new(None, 0, 5),
            false,
        ),
        Error::Ok
    );

    assert_eq!(
        resource_entry_details(&db, key.string()).map(|details| details.body_end),
        Some(initial_body_end)
    );
    assert_eq!(store.get_size_of_all_entries(), initial_size);
    read_and_verify_data(&store, &key, res_id, 0, 10, 10, false, initial);
    check_blob_data(&db, res_id, &[(0, initial)]);
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        initial_body_end,
        key.string().len() as i64 + initial_body_end,
    );
}

#[test]
fn write_entry_data_zero_length_buffer_no_truncate() {
    let (db, store, key, res_id) = store_with_one_entry();
    let initial: &[u8] = b"1234567890";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, initial, false);
    check_blob_data(&db, res_id, &[(0, initial)]);
    let initial_body_end = initial.len() as i64;
    let initial_size = store.get_size_of_all_entries();

    // A zero-length buffer without truncate is a no-op.
    let zero_buffer: Rc<dyn IOBuffer> = Rc::new(IOBufferWithSize::new(0));
    assert_eq!(
        sync_write_buffer(
            &store,
            &key,
            res_id,
            initial_body_end,
            EntryWriteBuffer::new(Some(zero_buffer), 0, 5),
            false,
        ),
        Error::Ok
    );

    assert_eq!(
        resource_entry_details(&db, key.string()).map(|details| details.body_end),
        Some(initial_body_end)
    );
    assert_eq!(store.get_size_of_all_entries(), initial_size);
    read_and_verify_data(&store, &key, res_id, 0, 10, 10, false, initial);
    check_blob_data(&db, res_id, &[(0, initial)]);
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        initial_body_end,
        key.string().len() as i64 + initial_body_end,
    );
}

#[test]
fn truncate_with_null_buffer_extending_body() {
    let (db, store, key, res_id) = store_with_one_entry();
    let initial: &[u8] = b"1234567890";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, initial, false);

    // Truncate to a larger size with a null buffer. The new space is zeros.
    let truncate_offset: i64 = 20;
    assert_eq!(
        sync_write_buffer(
            &store,
            &key,
            res_id,
            10,
            EntryWriteBuffer::new(None, 0, truncate_offset),
            true,
        ),
        Error::Ok
    );

    let mut expected = initial.to_vec();
    expected.resize(20, 0);
    read_and_verify_data(&store, &key, res_id, 0, 20, 20, false, &expected);
    check_blob_data(&db, res_id, &[(0, initial)]);
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        truncate_offset,
        key.string().len() as i64 + initial.len() as i64,
    );
}

#[test]
fn extend_with_null_buffer_no_truncate() {
    let (db, store, key, res_id) = store_with_one_entry();
    let initial: &[u8] = b"1234567890";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, initial, false);

    // Extend to a larger size with a null buffer, without truncate. The new
    // space is zeros.
    let extend_offset: i64 = 20;
    assert_eq!(
        sync_write_buffer(
            &store,
            &key,
            res_id,
            10,
            EntryWriteBuffer::new(None, 0, extend_offset),
            false,
        ),
        Error::Ok
    );

    let mut expected = initial.to_vec();
    expected.resize(20, 0);
    read_and_verify_data(&store, &key, res_id, 0, 20, 20, false, &expected);
    check_blob_data(&db, res_id, &[(0, initial)]);
    verify_body_end_and_bytes_usage(
        &db,
        key.string(),
        extend_offset,
        key.string().len() as i64 + initial.len() as i64,
    );
}

/// Writes `data` at `offset` with a buffer of its own, for the complex overlap
/// test.
fn write_bytes(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    old_body_end: i64,
    offset: i64,
    data: &[u8],
    truncate: bool,
) {
    write_data_and_assert_success(store, key, res_id, old_body_end, offset, data, truncate);
}

#[test]
fn write_entry_data_complex_overlap() {
    let (db, store, key, res_id) = store_with_one_entry();

    // 1. Initial write.
    write_bytes(&store, &key, res_id, 0, 0, b"0123456789", false);
    read_and_verify_data(&store, &key, res_id, 0, 10, 10, false, b"0123456789");
    check_blob_data(&db, res_id, &[(0, b"0123456789")]);

    // 2. Overwrite the middle.
    write_bytes(&store, &key, res_id, 10, 2, b"AAAA", false);
    read_and_verify_data(&store, &key, res_id, 0, 10, 10, false, b"01AAAA6789");
    check_blob_data(&db, res_id, &[(0, b"01"), (2, b"AAAA"), (6, b"6789")]);

    // 3. Overwrite the end.
    write_bytes(&store, &key, res_id, 10, 8, b"BB", false);
    read_and_verify_data(&store, &key, res_id, 0, 10, 10, false, b"01AAAA67BB");
    check_blob_data(
        &db,
        res_id,
        &[(0, b"01"), (2, b"AAAA"), (6, b"67"), (8, b"BB")],
    );

    // 4. Overwrite the beginning.
    write_bytes(&store, &key, res_id, 10, 0, b"C", false);
    read_and_verify_data(&store, &key, res_id, 0, 10, 10, false, b"C1AAAA67BB");
    check_blob_data(
        &db,
        res_id,
        &[(0, b"C"), (1, b"1"), (2, b"AAAA"), (6, b"67"), (8, b"BB")],
    );

    // 5. Overwrite all.
    write_bytes(&store, &key, res_id, 10, 0, b"DDDDDDDDDD", false);
    read_and_verify_data(&store, &key, res_id, 0, 10, 10, false, b"DDDDDDDDDD");
    check_blob_data(&db, res_id, &[(0, b"DDDDDDDDDD")]);

    // 6. Append.
    write_bytes(&store, &key, res_id, 10, 10, b"E", false);
    read_and_verify_data(&store, &key, res_id, 0, 11, 11, false, b"DDDDDDDDDDE");
    check_blob_data(&db, res_id, &[(0, b"DDDDDDDDDD"), (10, b"E")]);

    // 7. Sparse write.
    write_bytes(&store, &key, res_id, 11, 12, b"F", false);
    read_and_verify_data(&store, &key, res_id, 0, 13, 13, false, b"DDDDDDDDDDE\0F");
    check_blob_data(&db, res_id, &[(0, b"DDDDDDDDDD"), (10, b"E"), (12, b"F")]);

    // 8. Overwrite with truncate.
    write_bytes(&store, &key, res_id, 13, 5, b"GG", true);
    read_and_verify_data(&store, &key, res_id, 0, 7, 7, false, b"DDDDDGG");
    check_blob_data(&db, res_id, &[(0, b"DDDDD"), (5, b"GG")]);

    // 9. Null buffer truncate.
    assert_eq!(
        sync_write_buffer(
            &store,
            &key,
            res_id,
            7,
            EntryWriteBuffer::new(None, 0, 5),
            true,
        ),
        Error::Ok
    );
    read_and_verify_data(&store, &key, res_id, 0, 5, 5, false, b"DDDDD");
    check_blob_data(&db, res_id, &[(0, b"DDDDD")]);

    // 10. Write into a sparse region.
    write_bytes(&store, &key, res_id, 5, 10, b"SPARSE", false);
    read_and_verify_data(
        &store,
        &key,
        res_id,
        0,
        16,
        16,
        false,
        b"DDDDD\0\0\0\0\0SPARSE",
    );
    check_blob_data(&db, res_id, &[(0, b"DDDDD"), (10, b"SPARSE")]);
}

#[test]
fn write_entry_data_with_multiple_buffers() {
    let (db, store, key, res_id) = store_with_one_entry();
    let data1: &[u8] = b"part1 ";
    let data2: &[u8] = b"part2 ";
    let data3: &[u8] = b"part3";
    let combined: Vec<u8> = [data1, data2, data3].concat();
    let write_buffer = EntryWriteBuffer {
        buffers: vec![
            Rc::new(StringIOBuffer::new(data1.to_vec())) as Rc<dyn IOBuffer>,
            Rc::new(StringIOBuffer::new(data2.to_vec())) as Rc<dyn IOBuffer>,
            Rc::new(StringIOBuffer::new(data3.to_vec())) as Rc<dyn IOBuffer>,
        ],
        size: i32::try_from(combined.len()).unwrap_or(i32::MAX),
        offset: 0,
    };
    assert_eq!(
        sync_write_buffer(&store, &key, res_id, 0, write_buffer, false),
        Error::Ok
    );

    // Read back and verify.
    let len = i32::try_from(combined.len()).unwrap_or(0);
    let body_end = combined.len() as i64;
    read_and_verify_data(&store, &key, res_id, 0, len, body_end, false, &combined);

    // The blob data in the table.
    check_blob_data(&db, res_id, &[(0, &combined)]);
}

/// `WriteEntryData()` of the fixture for a new entry: the `ResIdOrTime` is a
/// time, so the store creates the entry.
fn sync_write_new_entry(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    time: Time,
    data: &[u8],
    doomed: bool,
) -> ResIdOrError {
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(data.to_vec()));
    let size = i32::try_from(data.len()).unwrap_or(i32::MAX);
    run_sync(|callback| {
        store.write_entry_data(
            key,
            &ResIdOrTime::Time(time),
            0,
            EntryWriteBuffer::new(Some(buffer), size, 0),
            false,
            doomed,
            false,
            0,
            callback,
        )
    })
}

#[test]
fn write_entry_data_creates_new() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("key");
    let data: &[u8] = b"more data";
    let time = clock.time_now();
    let res_id =
        sync_write_new_entry(&store, &key, time, data, false).expect("the entry is created");

    assert_eq!(store.get_entry_count(), 1);
    let details = resource_entry_details(&db, key.string()).expect("the entry exists");
    assert_eq!(details.body_end, data.len() as i64);
    assert_eq!(details.last_used, time);
    check_blob_data(&db, res_id, &[(0, data)]);
}

#[test]
fn write_entry_data_creates_new_doomed() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("key");
    let data: &[u8] = b"more data";
    let time = clock.time_now();
    let res_id =
        sync_write_new_entry(&store, &key, time, data, true).expect("the entry is created");

    // The entry count does not increase.
    assert_eq!(store.get_entry_count(), 0);

    // The entry exists, and is doomed.
    let details = resource_entry_details(&db, key.string()).expect("the entry exists");
    assert!(details.doomed);
    assert_eq!(details.body_end, data.len() as i64);
    assert_eq!(details.last_used, time);
    check_blob_data(&db, res_id, &[(0, data)]);

    // A doomed entry takes no size in the store, and OpenEntry fails.
    assert_eq!(store.get_size_of_all_entries(), 0);
    assert_eq!(sync_open_entry(&store, &key).err(), Some(Error::NotFound));
}

#[test]
fn write_entry_data_invalid_data_body_end_mismatch() {
    let (_db, store, key, res_id) = store_with_one_entry();
    // Write the initial data, which sets body_end to its size.
    let initial: &[u8] = b"0123456789";
    write_data_and_assert_success(&store, &key, res_id, 0, 0, initial, false);

    // Write again with a wrong old_body_end.
    assert_eq!(
        sync_write_buffer(
            &store,
            &key,
            res_id,
            5,
            EntryWriteBuffer::new(Some(Rc::new(StringIOBuffer::new(b"abc".to_vec()))), 3, 8),
            false,
        ),
        Error::BodyEndMismatch
    );
}

/// `OpenNextEntry()` of the fixture.
fn sync_open_next_entry(
    store: &SqlPersistentStore,
    iterator: EntryIterator,
) -> OptionalEntryInfoWithKeyAndIterator {
    run_sync(|callback| store.open_next_entry(&iterator, callback))
}

#[test]
fn open_next_entry_empty_cache() {
    let db = new_db();
    let store = store_on(&db, Histograms::default(), features_with(&[]));
    assert!(sync_open_next_entry(&store, EntryIterator::default()).is_none());
}

#[test]
fn open_next_entry_single_entry() {
    let db = new_db();
    let store = store_on(&db, Histograms::default(), features_with(&[]));
    let key = make_key("my-key");
    let created_res_id = create_entry_and_get_res_id(&store, &key);

    // Open the first, and only, entry.
    let next1 = sync_open_next_entry(&store, EntryIterator::default()).expect("an entry");
    assert_eq!(next1.key.string(), key.string());
    assert_eq!(next1.info.res_id, created_res_id);
    assert!(next1.info.opened);
    assert_eq!(next1.info.body_end, 0);
    let head = next1.info.head.as_ref().expect("the head is there");
    assert_eq!(head.size(), 0);

    // Nothing is left after it.
    assert!(sync_open_next_entry(&store, next1.iterator).is_none());
}

#[test]
fn open_next_entry_multiple_entries() {
    let db = new_db();
    let store = store_on(&db, Histograms::default(), features_with(&[]));
    let key1 = make_key("key1");
    let key2 = make_key("key2");
    let key3 = make_key("key3");
    let res_id1 = create_entry_and_get_res_id(&store, &key1);
    let res_id2 = create_entry_and_get_res_id(&store, &key2);
    let res_id3 = create_entry_and_get_res_id(&store, &key3);

    // Entries come in the reverse order of their creation: descending res_id.
    let next = sync_open_next_entry(&store, EntryIterator::default()).expect("an entry");
    assert_eq!(next.key.string(), key3.string());
    assert_eq!(next.info.res_id, res_id3);

    let next = sync_open_next_entry(&store, next.iterator).expect("an entry");
    assert_eq!(next.key.string(), key2.string());
    assert_eq!(next.info.res_id, res_id2);

    let next = sync_open_next_entry(&store, next.iterator).expect("an entry");
    assert_eq!(next.key.string(), key1.string());
    assert_eq!(next.info.res_id, res_id1);

    assert!(sync_open_next_entry(&store, next.iterator).is_none());
}

#[test]
fn open_next_entry_skips_doomed() {
    let db = new_db();
    let store = store_on(&db, Histograms::default(), features_with(&[]));
    let key1 = make_key("key1");
    let key_to_doom = make_key("key-to-doom");
    let key3 = make_key("key3");
    assert!(sync_create_entry(&store, &key1).is_ok());
    let res_id_to_doom = create_entry_and_get_res_id(&store, &key_to_doom);
    assert!(sync_create_entry(&store, &key3).is_ok());

    // Doom the middle entry.
    assert_eq!(
        sync_doom_entry(&store, &key_to_doom, res_id_to_doom),
        Error::Ok
    );

    // The doomed entry is skipped.
    let next = sync_open_next_entry(&store, EntryIterator::default()).expect("an entry");
    assert_eq!(next.key.string(), key3.string());
    let next = sync_open_next_entry(&store, next.iterator).expect("an entry");
    assert_eq!(next.key.string(), key1.string());
    assert!(sync_open_next_entry(&store, next.iterator).is_none());
}

/// `CalculateSizeOfEntriesBetween()` of the fixture.
fn sync_calculate_size_of_entries_between(
    store: &SqlPersistentStore,
    initial_time: Time,
    end_time: Time,
) -> Int64OrError {
    run_sync(|callback| store.calculate_size_of_entries_between(initial_time, end_time, callback))
}

/// A store on a new database, whose entries get the time of `clock` as
/// `last_used`, as the fixture's `CreateEntry` does with `Time::Now()`.
fn clock_store() -> (MemoryDbHandle, SharedClock, Rc<SqlPersistentStore>) {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    (db, clock, store)
}

#[test]
fn calculate_size_of_entries_between() {
    let (_db, clock, store) = clock_store();

    // Empty cache.
    assert_eq!(
        sync_calculate_size_of_entries_between(&store, TIME_MIN, Time::MAX),
        Ok(0)
    );

    let key1 = make_key("key1");
    let data1 = b"apple";
    let key2 = make_key("key2");
    let data2 = b"orange";
    let key3 = make_key("key3");
    let data3 = b"pineapple";

    let size1 = i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE) + 4 + 5;
    let size2 = i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE) + 4 + 6;
    let size3 = i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE) + 4 + 9;

    // Create entry 1.
    clock.advance(TimeDelta::from_minutes(1));
    let time1 = clock.time_now();
    let res_id1 = create_entry_now(&store, &clock, &key1)
        .expect("create entry 1")
        .res_id;
    write_data_and_assert_success(&store, &key1, res_id1, 0, 0, data1, false);

    // Create entry 2.
    clock.advance(TimeDelta::from_minutes(1));
    let time2 = clock.time_now();
    let res_id2 = create_entry_now(&store, &clock, &key2)
        .expect("create entry 2")
        .res_id;
    write_data_and_assert_success(&store, &key2, res_id2, 0, 0, data2, false);

    // Create entry 3.
    clock.advance(TimeDelta::from_minutes(1));
    let time3 = clock.time_now();
    let res_id3 = create_entry_now(&store, &clock, &key3)
        .expect("create entry 3")
        .res_id;
    write_data_and_assert_success(&store, &key3, res_id3, 0, 0, data3, false);

    // Total size.
    assert_eq!(store.get_size_of_all_entries(), size1 + size2 + size3);

    // All entries (fast path).
    assert_eq!(
        sync_calculate_size_of_entries_between(&store, TIME_MIN, Time::MAX),
        Ok(size1 + size2 + size3)
    );

    // All entries (regular path).
    assert_eq!(
        sync_calculate_size_of_entries_between(
            &store,
            TIME_MIN,
            Time::MAX - TimeDelta::from_secs(1)
        ),
        Ok(size1 + size2 + size3)
    );

    // Only entry 2.
    assert_eq!(
        sync_calculate_size_of_entries_between(&store, time2, time3),
        Ok(size2)
    );

    // Entries 1 and 2.
    assert_eq!(
        sync_calculate_size_of_entries_between(&store, time1, time3),
        Ok(size1 + size2)
    );

    // Entries 2 and 3.
    assert_eq!(
        sync_calculate_size_of_entries_between(&store, time2, Time::MAX),
        Ok(size2 + size3)
    );

    // No entries.
    assert_eq!(
        sync_calculate_size_of_entries_between(
            &store,
            time3 + TimeDelta::from_minutes(1),
            Time::MAX
        ),
        Ok(0)
    );
}

#[test]
fn calculate_size_of_entries_between_overflow() {
    let (db, clock, store) = clock_store();

    let key1 = make_key("key1");
    let key2 = make_key("key2");

    let time1 = clock.time_now();
    clock.advance(TimeDelta::from_minutes(1));
    assert!(create_entry_now(&store, &clock, &key1).is_ok());

    clock.advance(TimeDelta::from_minutes(1));
    assert!(create_entry_now(&store, &clock, &key2).is_ok());

    clock.advance(TimeDelta::from_minutes(1));

    // Manually set bytes_usage to large values for both entries.
    db.borrow_mut().set_bytes_usage(key1.string(), i64::MAX / 2);
    db.borrow_mut()
        .set_bytes_usage(key2.string(), i64::MAX / 2 + 100);

    // The sum of bytes_usage for both entries plus the static overhead will
    // overflow int64_t. The sum should saturate at max().
    assert_eq!(
        sync_calculate_size_of_entries_between(&store, time1, Time::MAX),
        Ok(i64::MAX)
    );
}

#[test]
fn calculate_size_of_entries_between_excludes_doomed() {
    let (_db, clock, store) = clock_store();

    let key1 = make_key("key1");
    let data1 = b"apple";
    let key2 = make_key("key2");
    let data2 = b"orange";

    let size2 = i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE) + 4 + 6;

    // Create entry 1.
    clock.advance(TimeDelta::from_minutes(1));
    let time1 = clock.time_now();
    let res_id1 = create_entry_now(&store, &clock, &key1)
        .expect("create entry 1")
        .res_id;
    write_data_and_assert_success(&store, &key1, res_id1, 0, 0, data1, false);

    // Create entry 2.
    clock.advance(TimeDelta::from_minutes(1));
    let res_id2 = create_entry_now(&store, &clock, &key2)
        .expect("create entry 2")
        .res_id;
    write_data_and_assert_success(&store, &key2, res_id2, 0, 0, data2, false);

    // Doom entry 1.
    assert_eq!(sync_doom_entry(&store, &key1, res_id1), Error::Ok);

    // Calculate size of all entries. Should only include entry 2.
    assert_eq!(
        sync_calculate_size_of_entries_between(&store, TIME_MIN, Time::MAX),
        Ok(size2)
    );

    // Calculate the size of the range, including the doomed entry, but the result
    // should not include the doomed entry.
    assert_eq!(
        sync_calculate_size_of_entries_between(&store, time1, Time::MAX),
        Ok(size2)
    );
}

#[test]
fn index_state() {
    let key1 = make_key("key1");
    let key2 = make_key("key2");

    let db = new_db();
    let store = make_store(
        std::slice::from_ref(&db),
        DEFAULT_MAX_BYTES,
        features_with(&[]),
        Histograms::default(),
    );

    // Before initialization, index is not ready.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::NotReady
    );

    // The fake calls the callback of `Initialize` before it returns, so the
    // state during initialization is not observed here.
    assert_eq!(init(&store), Error::Ok);

    // Even after the initialization finished, index is not ready.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::NotReady
    );

    // Load the in memory index.
    assert!(sync_load_in_memory_index(&store));

    // Calling LoadInMemoryIndex should not cause crash.
    assert!(sync_load_in_memory_index(&store));

    // After loading the in memory index, returns kHashNotFound.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashNotFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashNotFound
    );

    // Create an entry.
    let res_id1 = create_entry_and_get_res_id(&store, &key1);

    // Now the hash for key1 should be found.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashFound
    );
    // Key2 should still not be found.
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashNotFound
    );

    // Create another entry.
    assert!(sync_create_entry(&store, &key2).is_ok());

    // Both hashes should be found.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashFound
    );

    // Doom the first entry.
    assert_eq!(sync_doom_entry(&store, &key1, res_id1), Error::Ok);

    // The hash for the doomed entry should be removed from the index.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashNotFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashFound
    );

    // Delete the second entry.
    assert_eq!(sync_delete_live_entry(&store, &key2), Error::Ok);

    // The hash for the deleted entry should be removed.
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashNotFound
    );

    // Re-create entry for key1.
    assert!(sync_create_entry(&store, &key1).is_ok());
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashFound
    );

    // Delete all entries.
    assert_eq!(sync_delete_all_entries(&store), Error::Ok);
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashNotFound
    );
}

// Test index reloading from a non-empty database.
#[test]
fn index_reloads() {
    let key1 = make_key("key1");
    let key2 = make_key("key2");

    let db = new_db();
    let store = create_and_init_store(&db);
    // Load the in memory index.
    assert!(sync_load_in_memory_index(&store));

    // Create two entries.
    assert!(sync_create_entry(&store, &key1).is_ok());
    assert!(sync_create_entry(&store, &key2).is_ok());

    // The hashes should be found.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashFound
    );

    // Close and reopen the store.
    drop(store);
    let store = create_and_init_store(&db);
    // Load the in memory index.
    assert!(sync_load_in_memory_index(&store));

    // The index should be re-populated.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_index_state_for_hash(make_key("other").hash()),
        IndexState::HashNotFound
    );
}

#[test]
fn load_index_on_init_feature() {
    let features = || features_with(&[("SqlDiskCacheLoadIndexOnInit", "true")]);
    let key1 = make_key("key1");
    let key2 = make_key("key2");

    let db = new_db();
    let store = store_on(&db, Histograms::default(), features());
    // Create two entries.
    assert!(sync_create_entry(&store, &key1).is_ok());
    assert!(sync_create_entry(&store, &key2).is_ok());

    // Close and reopen the store.
    drop(store);
    let store = make_store(
        std::slice::from_ref(&db),
        DEFAULT_MAX_BYTES,
        features(),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);

    // The index should be loaded on init.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_index_state_for_hash(make_key("other").hash()),
        IndexState::HashNotFound
    );

    // MaybeLoadInMemoryIndex() should not cause crash.
    assert!(sync_load_in_memory_index(&store));
}

#[test]
fn index_load_not_initialized_failure() {
    let db = new_db();
    let store = make_store(
        std::slice::from_ref(&db),
        DEFAULT_MAX_BYTES,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(
        run_sync(|callback| store.maybe_load_in_memory_index(callback)),
        Error::NotInitialized
    );
}

#[test]
fn simulate_db_failure_initialization_failure() {
    let db = new_db();
    let store = make_store(
        std::slice::from_ref(&db),
        DEFAULT_MAX_BYTES,
        features_with(&[]),
        Histograms::default(),
    );
    store.set_simulate_db_failure_for_testing(true);
    assert_eq!(init(&store), Error::FailedForTesting);
}

#[test]
fn simulate_db_failure() {
    let db = new_db();
    let clock = SharedClock::new();
    let store = store_on_with_clock(&db, &clock);
    let key = make_key("my-key");
    let res_id1 = SqlPersistentStoreResId(1);

    // The database fails from now on.
    store.set_simulate_db_failure_for_testing(true);

    let create_result = sync_create_entry(&store, &key);
    assert_eq!(create_result.err(), Some(Error::FailedForTesting));

    let open_result = sync_open_entry(&store, &key);
    assert_eq!(open_result.err(), Some(Error::FailedForTesting));

    let open_or_create_result = sync_open_or_create_entry(&store, &key);
    assert_eq!(open_or_create_result.err(), Some(Error::FailedForTesting));

    assert_eq!(
        sync_doom_entry(&store, &key, res_id1),
        Error::FailedForTesting
    );

    assert_eq!(
        sync_delete_doomed_entry(&store, &key, res_id1),
        Error::FailedForTesting
    );

    assert_eq!(
        sync_delete_live_entry(&store, &key),
        Error::FailedForTesting
    );

    assert_eq!(sync_delete_all_entries(&store), Error::FailedForTesting);

    let now = clock.time_now();
    assert_eq!(
        sync_delete_live_entries_between(&store, now, now + TimeDelta::from_secs(1), Vec::new()),
        Error::FailedForTesting
    );

    assert_eq!(
        sync_update_entry_last_used_by_key(&store, &key, now),
        Error::FailedForTesting
    );

    assert_eq!(
        sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id1),
            None,
            EntryWriteBuffer::new(None, 0, 0),
            now,
            None,
            None,
            0,
            false,
        )
        .err(),
        Some(Error::FailedForTesting)
    );

    // Prepare new header data.
    let new_head_data = b"new_header_data";
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(new_head_data.to_vec()));
    assert_eq!(
        sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id1),
            None,
            EntryWriteBuffer::new(None, 0, 0),
            now,
            None,
            Some(buffer.clone()),
            i64::try_from(new_head_data.len()).unwrap_or(0),
            false,
        )
        .err(),
        Some(Error::FailedForTesting)
    );

    assert_eq!(
        sync_write_entry_data(&store, &key, res_id1, 0, 0, b"", false),
        Error::FailedForTesting
    );

    assert_eq!(
        sync_read_entry_data(&store, &key, res_id1, 0, buffer.clone(), 0, 0, false).err(),
        Some(Error::FailedForTesting)
    );

    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id1, 0, 100).net_error,
        net_base_s2::net_error_list::ERR_FAILED
    );

    assert_eq!(
        sync_calculate_size_of_entries_between(&store, now, now + TimeDelta::from_secs(1)),
        Err(Error::FailedForTesting)
    );

    assert_eq!(
        run_sync(|callback| store.start_eviction(
            Vec::new(),
            false,
            Arc::new(AtomicBool::new(false)),
            callback
        )),
        Error::FailedForTesting
    );

    assert!(sync_open_next_entry(&store, EntryIterator::default()).is_none());

    assert_eq!(
        run_sync(|callback| store.maybe_load_in_memory_index(callback)),
        Error::FailedForTesting
    );

    store.set_simulate_db_failure_for_testing(false);

    assert!(sync_create_entry(&store, &key).is_ok());
    assert!(sync_open_entry(&store, &key).is_ok());
}

#[test]
fn after_raze_and_poisoned() {
    let db = new_db();
    let store = create_and_init_store(&db);

    store.raze_and_poison_for_testing();

    let key = make_key("my-key");
    let res_id1 = SqlPersistentStoreResId(1);
    assert_eq!(
        sync_create_entry(&store, &key).err(),
        Some(Error::DatabaseClosed)
    );

    assert_eq!(
        sync_open_entry(&store, &key).err(),
        Some(Error::DatabaseClosed)
    );

    assert_eq!(
        sync_open_or_create_entry(&store, &key).err(),
        Some(Error::DatabaseClosed)
    );

    assert_eq!(
        sync_doom_entry(&store, &key, res_id1),
        Error::DatabaseClosed
    );

    assert_eq!(
        sync_delete_doomed_entry(&store, &key, res_id1),
        Error::DatabaseClosed
    );

    assert_eq!(sync_delete_live_entry(&store, &key), Error::DatabaseClosed);

    assert_eq!(sync_delete_all_entries(&store), Error::DatabaseClosed);

    let now = Time::UNIX_EPOCH + TimeDelta::from_days(1);
    assert_eq!(
        sync_delete_live_entries_between(&store, now, now + TimeDelta::from_secs(1), Vec::new()),
        Error::DatabaseClosed
    );

    assert_eq!(
        sync_update_entry_last_used_by_key(&store, &key, now),
        Error::DatabaseClosed
    );

    assert_eq!(
        sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id1),
            None,
            EntryWriteBuffer::new(None, 0, 0),
            now,
            None,
            None,
            0,
            false,
        )
        .err(),
        Some(Error::DatabaseClosed)
    );

    // Prepare new header data.
    let new_head_data = b"new_header_data";
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(new_head_data.to_vec()));
    assert_eq!(
        sync_write_entry_data_and_metadata(
            &store,
            &key,
            Some(res_id1),
            None,
            EntryWriteBuffer::new(None, 0, 0),
            now,
            None,
            Some(buffer.clone()),
            i64::try_from(new_head_data.len()).unwrap_or(0),
            false,
        )
        .err(),
        Some(Error::DatabaseClosed)
    );

    assert_eq!(
        sync_write_entry_data(&store, &key, res_id1, 0, 0, b"", false),
        Error::DatabaseClosed
    );

    assert_eq!(
        sync_read_entry_data(&store, &key, res_id1, 0, buffer.clone(), 0, 0, false).err(),
        Some(Error::DatabaseClosed)
    );

    assert_eq!(
        sync_get_entry_available_range(&store, &key, res_id1, 0, 100).net_error,
        net_base_s2::net_error_list::ERR_FAILED
    );

    assert_eq!(
        sync_calculate_size_of_entries_between(&store, now, now + TimeDelta::from_secs(1)),
        Err(Error::DatabaseClosed)
    );

    assert_eq!(
        run_sync(|callback| store.start_eviction(
            Vec::new(),
            false,
            Arc::new(AtomicBool::new(false)),
            callback
        )),
        Error::DatabaseClosed
    );

    assert!(sync_open_next_entry(&store, EntryIterator::default()).is_none());

    assert_eq!(
        run_sync(|callback| store.maybe_load_in_memory_index(callback)),
        Error::DatabaseClosed
    );
}

#[test]
fn should_start_eviction_returns_false_after_raze_and_poisoned() {
    // Use a small max_bytes to make it easy to cross the high watermark.
    let max_bytes = 10000;
    let db = new_db();
    let store = make_store(
        std::slice::from_ref(&db),
        max_bytes,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);

    assert_ne!(store.get_eviction_urgency(), EvictionUrgency::Needed);

    // Add entries until the size is just over the high watermark.
    let mut i = 0;
    while store.get_eviction_urgency() != EvictionUrgency::Needed {
        let key = make_key(&format!("key{i}"));
        i += 1;
        assert!(sync_create_entry(&store, &key).is_ok());
    }

    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::Needed);

    store.raze_and_poison_for_testing();

    assert_eq!(
        sync_create_entry(&store, &make_key("test")).err(),
        Some(Error::DatabaseClosed)
    );

    assert_ne!(store.get_eviction_urgency(), EvictionUrgency::Needed);
}

#[test]
fn get_eviction_urgency() {
    let max_bytes = 10000;
    let db = new_db();
    let store = make_store(
        std::slice::from_ref(&db),
        max_bytes,
        features_with(&[]),
        Histograms::default(),
    );
    assert_eq!(init(&store), Error::Ok);

    let high_watermark =
        max_bytes * i64::from(SQL_BACKEND_EVICTION_HIGH_WATER_MARK_PERMILLE) / 1000;
    let idle_time_high_watermark =
        max_bytes * i64::from(SQL_BACKEND_IDLE_TIME_EVICTION_HIGH_WATER_MARK_PERMILLE) / 1000;

    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::NotNeeded);

    // Add entries until the size is just over the idle time high watermark.
    let mut i = 0;
    while store.get_size_of_all_entries() <= idle_time_high_watermark {
        let key = make_key(&format!("key{i}"));
        i += 1;
        assert!(sync_create_entry(&store, &key).is_ok());
    }

    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::IdleTime);

    // Add more entries until the size is just over the high watermark.
    while store.get_size_of_all_entries() <= high_watermark {
        let key = make_key(&format!("key{i}"));
        i += 1;
        assert!(sync_create_entry(&store, &key).is_ok());
    }

    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::Needed);
}

/// A store on one fake database whose shard can defer its callbacks. The
/// store is not initialized. The test keeps a [`PendingHandle`], which does not
/// keep the shard alive.
fn pending_store(db: &MemoryDbHandle) -> (Rc<SqlPersistentStore>, PendingHandle) {
    let features = features_with(&[]);
    let clock = Arc::new(SharedClock::new());
    let shard = MemoryShard::new(
        db.clone(),
        Histograms::default(),
        SQL_DISK_CACHE_LOAD_INDEX_ON_INIT.get(&features),
        SqlPersistentStoreShardId(0),
        EvictionSettings::from_features(&features),
        clock.clone(),
    );
    let pending = shard.pending_handle();
    let store = SqlPersistentStore::new(
        features,
        Histograms::default(),
        clock,
        DEFAULT_MAX_BYTES,
        vec![Arc::new(InlineRunner) as Arc<dyn ShardTaskRunner>],
        vec![Box::new(shard) as Box<dyn BackendShard>],
        None,
        Box::new(NoAsyncTaskManager),
    );
    (store, pending)
}

/// [`pending_store`], initialized with the callbacks run at once, as the
/// fixture's `CreateAndInitStore` does.
fn initialized_pending_store(db: &MemoryDbHandle) -> (Rc<SqlPersistentStore>, PendingHandle) {
    let (store, pending) = pending_store(db);
    assert_eq!(init(&store), Error::Ok);
    (store, pending)
}

/// A store with a deferring shard has its callbacks queued after `set_defer`
/// (`store_.reset()` in the C++ tests) and dropped with the store. Each test
/// drops the store, flushes the queue, and checks that the callback did not run.
fn assert_callback_not_run_after_store_destruction(
    store: Rc<SqlPersistentStore>,
    pending: &PendingHandle,
    callback_run: &Cell<bool>,
) {
    drop(store);
    flush_pending(pending);
    assert!(!callback_run.get());
}

#[test]
fn initialize_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = pending_store(&db);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.initialize(Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn create_entry_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.create_entry(&key, Time::default(), Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn open_entry_callback_not_run_on_store_destruction() {
    let db = new_db();
    let key = make_key("my-key");
    {
        let (store, _pending) = initialized_pending_store(&db);
        assert!(sync_create_entry(&store, &key).is_ok());
    }
    let (store, pending) = initialized_pending_store(&db);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.open_entry(&key, Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn open_or_create_entry_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.open_or_create_entry(&key, Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn doom_entry_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.doom_entry(&key, res_id, false, Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn delete_doomed_entry_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    assert_eq!(sync_doom_entry(&store, &key, res_id), Error::Ok);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.delete_doomed_entry(&key, res_id, Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn delete_live_entry_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    assert!(sync_create_entry(&store, &key).is_ok());
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.delete_live_entry(&key, Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn delete_all_entries_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.delete_all_entries(Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn open_next_entry_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.open_next_entry(&EntryIterator::default(), Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn delete_live_entries_between_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.delete_live_entries_between(
        Time::default(),
        Time::MAX,
        Vec::new(),
        Box::new(move |_| run.set(true)),
    );
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn update_entry_last_used_by_key_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    assert!(sync_create_entry(&store, &key).is_ok());
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.update_entry_last_used_by_key(&key, Time::default(), Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn update_last_used_by_res_id_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.write_entry_data_and_metadata(
        &key,
        Some(res_id),
        None,
        EntryWriteBuffer::new(None, 0, 0),
        Time::default(),
        None,
        None,
        0,
        false,
        Box::new(move |_| run.set(true)),
    );
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn update_entry_header_and_last_used_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    let callback_run = Rc::new(Cell::new(false));
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(b"data".to_vec()));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.write_entry_data_and_metadata(
        &key,
        Some(res_id),
        None,
        EntryWriteBuffer::new(None, 0, 0),
        Time::default(),
        None,
        Some(buffer),
        4,
        false,
        Box::new(move |_| run.set(true)),
    );
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn write_data_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    let data = b"hello world".to_vec();
    let size = i32::try_from(data.len()).unwrap_or(i32::MAX);
    let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(data));
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.write_entry_data(
        &key,
        &ResIdOrTime::ResId(res_id),
        0,
        EntryWriteBuffer::new(Some(buffer), size, 0),
        false,
        false,
        false,
        0,
        Box::new(move |_| run.set(true)),
    );
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn read_data_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(10));
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.read_entry_data(
        &key,
        res_id,
        0,
        buffer,
        10,
        10,
        false,
        Box::new(move |_| run.set(true)),
    );
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn get_entry_available_range_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.get_entry_available_range(&key, res_id, 0, 100, Box::new(move |_| run.set(true)));
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn calculate_size_of_entries_between_callback_not_run_on_store_destruction() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.calculate_size_of_entries_between(
        Time::default(),
        Time::MAX,
        Box::new(move |_| run.set(true)),
    );
    assert_callback_not_run_after_store_destruction(store, &pending, &callback_run);
}

#[test]
fn deferred_callback_runs_when_flushed_while_store_is_alive() {
    let db = new_db();
    let (store, pending) = initialized_pending_store(&db);
    let key = make_key("my-key");
    let callback_run = Rc::new(Cell::new(false));
    set_defer(&pending, true);
    let run = callback_run.clone();
    store.open_or_create_entry(&key, Box::new(move |result| run.set(result.is_ok())));
    assert!(!callback_run.get());
    flush_pending(&pending);
    assert!(callback_run.get());
}

/// The part of `StaticResourceSizeEstimation` that the fake can check. The
/// C++ test then measures the database file, which the fake does not have.
#[test]
fn static_resource_size_estimation() {
    let db = new_db();
    let store = store_on(&db, Histograms::default(), features_with(&[]));
    const NUM_ENTRIES: i64 = 1000;
    const KEY_SIZE: usize = 100;
    let mut total_key_size: i64 = 0;
    for i in 0..NUM_ENTRIES {
        // A key of a fixed size.
        let key_str = format!("key-{i:04}");
        let key_str = format!("{key_str:<KEY_SIZE$}");
        let key = make_key(&key_str);
        assert!(sync_create_entry(&store, &key).is_ok());
        total_key_size += i64::try_from(key.string().len()).unwrap_or(0);
    }
    assert_eq!(store.get_entry_count(), 1000);
    // The size calculated by the store.
    assert_eq!(
        store.get_size_of_all_entries(),
        total_key_size + NUM_ENTRIES * i64::from(SQL_BACKEND_STATIC_RESOURCE_SIZE)
    );
}
