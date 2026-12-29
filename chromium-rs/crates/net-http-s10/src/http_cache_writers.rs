// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_cache_writers.{h,cc}`: `HttpCache::Writers`.
//!
//! If several transactions read the same cache entry at once, their reads
//! from the network are synchronized here. One network transaction feeds
//! every transaction in the group, and the data is written to the entry once.
//!
//! The C++ class calls the transaction, the disk entry, the network
//! transaction, the cache and the zstd compressor. Those are not ported
//! here, so they are traits:
//!
//! - [`WriterTransaction`] is `HttpCache::Transaction` as the writers use it.
//! - [`WriterEntry`] is the disk entry of an `ActiveEntry`.
//! - [`WriterCache`] is the set of `HttpCache` calls that the writers make.
//! - [`WritersDeps`] supplies the header dependencies, the feature flags, the
//!   compressor, the task queue and the clock.
//! - [`CacheBodyCompressor`] is `net::CacheBodyCompressor`.
//!
//! The network transaction is an [`HttpTransaction`] from `net-http-s4`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::feature::Feature;
use chromium_base::time::{TimeDelta, TimeTicks};
use net_base_s2::net_error_list::{
    ERR_CACHE_RACE, ERR_CACHE_WRITE_FAILURE, ERR_CONTENT_LENGTH_MISMATCH, ERR_FAILED,
    ERR_IO_PENDING, OK,
};
use net_base_s2::request_priority::{RequestPriority, MINIMUM_PRIORITY};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::features::{HTTP_CACHE_ZSTD_COMPRESSION, HTTP_CACHE_ZSTD_DECOMPRESSION};
use net_base_s3::load_states::LoadState;
use net_base_s4::io_buffer::{IOBuffer, PickledIOBuffer};
use net_http_s1::http_response_headers::ResponseHeadersDeps;
use net_http_s4::disk_cache::Entry;
use net_http_s4::http_response_info::{HttpResponseInfo, HttpResponseInfoDeps};
use net_http_s4::http_transaction::HttpTransaction;
use net_http_s5::http_cache::{
    ActiveEntry, CacheTransaction, ParallelWritingPattern, TransactionRef, RESPONSE_CONTENT_INDEX,
    RESPONSE_INFO_INDEX,
};
use net_http_s9::partial_data::PartialData;

/// `kMaxFinalizeRounds` in `http_cache_writers.cc`.
const MAX_FINALIZE_ROUNDS: i32 = 32;

/// `HTTP_OK` (200), as in `net/http/http_status_code.h`.
const HTTP_OK: i32 = 200;
/// `HTTP_NOT_MODIFIED` (304), as in `net/http/http_status_code.h`.
const HTTP_NOT_MODIFIED: i32 = 304;

/// `shared_dictionary::kSharedBrotliContentEncodingName`.
const SHARED_BROTLI_CONTENT_ENCODING_NAME: &[u8] = b"dcb";
/// `shared_dictionary::kSharedZstdContentEncodingName`.
const SHARED_ZSTD_CONTENT_ENCODING_NAME: &[u8] = b"dcz";

/// `IsValidResponseForWriter`. A response with no headers is not valid. A
/// response that is not partial must be 200 or 304.
fn is_valid_response_for_writer(is_partial: bool, response_info: &HttpResponseInfo) -> bool {
    let Some(headers) = response_info.headers.as_ref() else {
        return false;
    };
    // Return false if the response code sent by the server is garbled. Both
    // 200 and 304 are valid since concurrent writing is supported.
    if !is_partial {
        let code = headers.response_code();
        if code != HTTP_OK && code != HTTP_NOT_MODIFIED {
            return false;
        }
    }
    true
}

/// `net::CacheBodyCompressor`: compresses the body for the cache. It is not
/// ported, so the caller supplies it through [`WritersDeps`].
pub trait CacheBodyCompressor {
    /// `Init()`. Returns false if the compressor cannot be made.
    fn init(&mut self) -> bool;
    /// `set_max_uncompressed_size_for_testing(size)`.
    fn set_max_uncompressed_size_for_testing(&mut self, size: i64);
    /// `Compress(input, is_last_chunk)`. Returns the number of compressed
    /// bytes written to the output buffer, or a negative error code.
    fn compress(&mut self, input: &[u8], is_last_chunk: bool) -> i32;
    /// `Finalize()`. Returns the number of bytes still to be flushed, or a
    /// negative error code.
    fn finalize(&mut self) -> i32;
    /// `output_buffer()`: the buffer that holds the compressed output.
    fn output_buffer(&self) -> Rc<dyn IOBuffer>;
    /// `output_length()`, in bytes.
    fn output_length(&self) -> usize;
    /// `total_input_bytes()`: the uncompressed bytes that were given.
    fn total_input_bytes(&self) -> i64;
}

/// The transaction, as `HttpCache::Writers` uses it. It is an
/// `HttpCache::Transaction`, so a transaction is also a [`CacheTransaction`].
pub trait WriterTransaction: CacheTransaction {
    /// `WriterAboutToBeRemovedFromEntry(result)`.
    fn writer_about_to_be_removed_from_entry(&self, result: i32);
    /// `AddDiskCacheWriteTime(elapsed)`.
    fn add_disk_cache_write_time(&self, elapsed: TimeDelta);
}

/// The disk entry of an `ActiveEntry`: `ActiveEntry::GetEntry()` and
/// `IsDoomed()`.
pub trait WriterEntry {
    /// `GetEntry()`: runs `f` on the disk entry. `f` must not use the entry
    /// again.
    fn with_disk_entry(&self, f: &mut dyn FnMut(&mut dyn Entry));
    /// `IsDoomed()`.
    fn is_doomed(&self) -> bool;
    /// The `ActiveEntry` that the cache keeps, if there is one. The cache
    /// calls take it.
    fn active_entry(&self) -> Option<Rc<ActiveEntry>>;
}

/// [`WriterEntry`] over an `ActiveEntry` that the cache keeps.
pub struct ActiveEntryRef(pub Rc<ActiveEntry>);

impl WriterEntry for ActiveEntryRef {
    fn with_disk_entry(&self, f: &mut dyn FnMut(&mut dyn Entry)) {
        self.0.with_disk_entry(|entry| f(entry));
    }

    fn is_doomed(&self) -> bool {
        self.0.is_doomed()
    }

    fn active_entry(&self) -> Option<Rc<ActiveEntry>> {
        Some(self.0.clone())
    }
}

/// The `HttpCache` calls that the writers make.
pub trait WriterCache {
    /// `WritersDoomEntryRestartTransactions(entry)`.
    fn writers_doom_entry_restart_transactions(&self, entry: Rc<dyn WriterEntry>);
    /// `WritersDoneWritingToEntry(entry, success, should_keep_entry,
    /// make_readers)`.
    fn writers_done_writing_to_entry(
        &self,
        entry: Rc<dyn WriterEntry>,
        success: bool,
        should_keep_entry: bool,
        make_readers: Vec<Rc<dyn WriterTransaction>>,
    );
    /// `compression_max_size_for_testing()`: `None` where C++ returns
    /// `std::nullopt`.
    fn compression_max_size_for_testing(&self) -> Option<i64>;
}

/// The services that the writers use that are not part of the cache.
pub trait WritersDeps {
    /// The dependencies of `HttpResponseInfo::MakePickle`.
    fn response_info_deps(&self) -> &dyn HttpResponseInfoDeps;
    /// The dependencies of `HttpResponseHeaders::HasStrongValidators`.
    fn response_headers_deps(&self) -> &dyn ResponseHeadersDeps;
    /// `base::FeatureList::IsEnabled(feature)`.
    fn is_feature_enabled(&self, feature: &Feature) -> bool;
    /// `std::make_unique<CacheBodyCompressor>()`. `init` is called after.
    fn create_compressor(&self) -> Box<dyn CacheBodyCompressor>;
    /// `base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask`.
    fn post_task(&self, task: Box<dyn FnOnce()>);
    /// `base::TimeTicks::Now()`.
    fn now_ticks(&self) -> TimeTicks;
}

/// [`WriterCache`] over the cache's [`CacheHandle`](net_http_s5::http_cache::CacheHandle).
/// The cache's own operations run as queued events, so no borrow of the
/// cache is held while the writers run.
pub struct CacheWriterHooks {
    handle: net_http_s5::http_cache::CacheHandle,
    compression_max_size: Option<i64>,
}

impl CacheWriterHooks {
    /// Makes the hooks. `compression_max_size` is the value that
    /// `HttpCache::compression_max_size_for_testing()` gives.
    pub fn new(
        handle: net_http_s5::http_cache::CacheHandle,
        compression_max_size: Option<i64>,
    ) -> Self {
        Self {
            handle,
            compression_max_size,
        }
    }
}

impl WriterCache for CacheWriterHooks {
    fn writers_doom_entry_restart_transactions(&self, entry: Rc<dyn WriterEntry>) {
        let Some(active) = entry.active_entry() else {
            return;
        };
        // `with` gives no answer while the cache is busy: then the event runs
        // when the cache is free.
        let mut active = Some(active);
        let done = self.handle.with(|state| {
            if let Some(active) = active.take() {
                state.writers_doom_entry_restart_transactions(active);
            }
        });
        if done.is_none() {
            if let Some(active) = active {
                self.handle.run(move |state| {
                    state.writers_doom_entry_restart_transactions(active);
                });
            }
        }
    }

    fn writers_done_writing_to_entry(
        &self,
        entry: Rc<dyn WriterEntry>,
        success: bool,
        should_keep_entry: bool,
        make_readers: Vec<Rc<dyn WriterTransaction>>,
    ) {
        let Some(active) = entry.active_entry() else {
            return;
        };
        let readers: Vec<TransactionRef> = make_readers
            .into_iter()
            .map(|reader| -> TransactionRef { reader })
            .collect();
        self.handle.run(move |state| {
            state.writers_done_writing_to_entry(active, success, should_keep_entry, readers);
        });
    }

    fn compression_max_size_for_testing(&self) -> Option<i64> {
        self.compression_max_size
    }
}

/// `HttpCache::Writers::TransactionInfo`: what the writers keep for each
/// transaction.
#[derive(Clone)]
pub struct TransactionInfo {
    /// `partial`: the range state of the transaction, if it is a range request.
    /// The transaction owns it, and the writers use it through this handle.
    pub partial: Option<Rc<RefCell<PartialData>>>,
    /// `truncated`.
    pub truncated: bool,
    /// `response_info`.
    pub response_info: HttpResponseInfo,
}

impl TransactionInfo {
    /// `TransactionInfo(partial, is_truncated, info)`.
    pub fn new(
        partial: Option<Rc<RefCell<PartialData>>>,
        truncated: bool,
        response_info: HttpResponseInfo,
    ) -> Self {
        Self {
            partial,
            truncated,
            response_info,
        }
    }
}

/// `HttpCache::Writers::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Unset,
    None,
    NetworkRead,
    NetworkReadComplete,
    CacheWriteData,
    CacheWriteDataComplete,
    CacheWriteCompressedFinalize,
    CacheWriteCompressedFinalizeComplete,
    CacheWriteCompressedMetadata,
    CacheWriteCompressedMetadataComplete,
}

/// `HttpCache::Writers::WaitingForRead`: a transaction that waits for the
/// active reader. Its buffer is filled with the data when the read completes.
struct WaitingForRead {
    read_buf: Rc<dyn IOBuffer>,
    read_buf_len: i32,
    write_len: i32,
    callback: CompletionOnceCallback,
}

/// One writer: the transaction and what the writers keep about it.
struct WriterSlot {
    transaction: Rc<dyn WriterTransaction>,
    info: TransactionInfo,
}

/// The data of `HttpCache::Writers` that is not the network transaction.
struct WritersState {
    next_state: State,
    network_read_only: bool,
    read_buf: Option<Rc<dyn IOBuffer>>,
    io_buf_len: i32,
    write_len: i32,
    compressor: Option<Box<dyn CacheBodyCompressor>>,
    compressing_for_cache: bool,
    compression_blocked: bool,
    compressed_write_len: i32,
    finalize_remaining: i32,
    finalize_rounds: i32,
    metadata_buf: Option<Rc<dyn IOBuffer>>,
    metadata_buf_len: i32,
    /// `active_transaction_`, as the transaction's identity.
    active_transaction: Option<u64>,
    /// Keyed by the transaction identity, as the C++ map is keyed by pointer.
    waiting_for_read: BTreeMap<u64, WaitingForRead>,
    /// `all_writers_`.
    all_writers: BTreeMap<u64, WriterSlot>,
    is_exclusive: bool,
    parallel_writing_pattern: ParallelWritingPattern,
    priority: RequestPriority,
    response_info_truncation: HttpResponseInfo,
    partial_do_not_truncate: bool,
    should_keep_entry: bool,
    /// `last_disk_cache_access_start_time_`. `None` is the null time.
    last_disk_cache_access_start_time: Option<TimeTicks>,
    /// `callback_`: the callback of the active transaction's `Read`.
    callback: Option<CompletionOnceCallback>,
    /// `cache_callback_`: runs at the end of `DoLoop`.
    cache_callback: Option<Box<dyn FnOnce()>>,
}

/// `HttpCache::Writers`. One group of transactions that write to one entry.
/// It is owned by the entry, and the group is ended with the cache's
/// `WritersDoneWritingToEntry`.
pub struct HttpCacheWriters {
    weak_self: Weak<HttpCacheWriters>,
    cache: Rc<dyn WriterCache>,
    deps: Rc<dyn WritersDeps>,
    entry: Rc<dyn WriterEntry>,
    /// The network transaction, kept apart from `state` so that a read can
    /// use it while the state is free.
    network_transaction: RefCell<Option<Box<dyn HttpTransaction>>>,
    state: RefCell<WritersState>,
}

impl HttpCacheWriters {
    /// `Writers(cache, entry)`. `cache` and `entry` must outlive the writers.
    pub fn new(
        cache: Rc<dyn WriterCache>,
        deps: Rc<dyn WritersDeps>,
        entry: Rc<dyn WriterEntry>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            cache,
            deps,
            entry,
            network_transaction: RefCell::new(None),
            state: RefCell::new(WritersState {
                next_state: State::None,
                network_read_only: false,
                read_buf: None,
                io_buf_len: 0,
                write_len: 0,
                compressor: None,
                compressing_for_cache: false,
                compression_blocked: false,
                compressed_write_len: 0,
                finalize_remaining: 0,
                finalize_rounds: 0,
                metadata_buf: None,
                metadata_buf_len: 0,
                active_transaction: None,
                waiting_for_read: BTreeMap::new(),
                all_writers: BTreeMap::new(),
                is_exclusive: false,
                parallel_writing_pattern: ParallelWritingPattern::None,
                priority: MINIMUM_PRIORITY,
                response_info_truncation: HttpResponseInfo::default(),
                partial_do_not_truncate: false,
                should_keep_entry: true,
                last_disk_cache_access_start_time: None,
                callback: None,
                cache_callback: None,
            }),
        })
    }

    /// `Read(buf, buf_len, callback, transaction)`. The transaction must be a
    /// member. Returns `ERR_IO_PENDING` if `callback` runs later.
    ///
    /// # Panics
    ///
    /// Panics if `transaction` is not a member, or if `buf_len` is not
    /// positive (the C++ `DCHECK`s).
    pub fn read(
        &self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        transaction: Rc<dyn WriterTransaction>,
    ) -> i32 {
        assert!(buf_len > 0, "Writers::Read: buf_len must be positive");
        let id = transaction.id();
        {
            let mut st = self.state.borrow_mut();
            // If another transaction invoked a Read which is currently ongoing,
            // then this transaction waits for the read to complete and gets its
            // buffer filled with the data returned from that read.
            if st.next_state != State::None {
                // `emplace`: a transaction that is already waiting keeps its
                // first entry, and the new callback is dropped with the value.
                st.waiting_for_read.entry(id).or_insert(WaitingForRead {
                    read_buf: buf,
                    read_buf_len: buf_len,
                    write_len: 0,
                    callback,
                });
                return ERR_IO_PENDING;
            }
            assert!(st.callback.is_none(), "Writers::Read: callback in use");
            assert!(st.active_transaction.is_none(), "Writers::Read: active");
            assert!(
                st.all_writers.contains_key(&id),
                "Writers::Read: not a member"
            );
            st.active_transaction = Some(id);
            st.read_buf = Some(buf);
            st.io_buf_len = buf_len;
            st.next_state = State::NetworkRead;
        }

        let rv = self.do_loop(OK);
        if rv == ERR_IO_PENDING {
            self.state.borrow_mut().callback = Some(callback);
        }
        rv
    }

    /// `StopCaching(keep_entry)`. Stops caching only if this is the only
    /// transaction. Returns true if caching can be stopped.
    pub fn stop_caching(&self, keep_entry: bool) -> bool {
        let doom = {
            let mut st = self.state.borrow_mut();
            // If this is the only transaction in Writers, then stopping will be
            // successful. If not, then other consumers are waiting to read from
            // the cache.
            if st.all_writers.len() != 1 {
                return false;
            }
            st.network_read_only = true;
            // If compression is active the entry cannot be kept safely.
            let keep_entry = keep_entry && !st.compressing_for_cache;
            // Clear compression state before notifying the cache.
            st.compressor = None;
            st.compressing_for_cache = false;
            if !keep_entry {
                st.should_keep_entry = false;
                true
            } else {
                false
            }
        };
        if doom {
            self.cache
                .writers_doom_entry_restart_transactions(self.entry.clone());
        }
        true
    }

    /// `AddTransaction(transaction, initial_writing_pattern, priority, info)`.
    /// Only call it if [`Self::can_add_writers`] says so.
    ///
    /// # Panics
    ///
    /// Panics if the transaction is already a member, or if the writing
    /// pattern does not match the members (the C++ `DCHECK`s).
    pub fn add_transaction(
        &self,
        transaction: Rc<dyn WriterTransaction>,
        initial_writing_pattern: ParallelWritingPattern,
        priority: RequestPriority,
        info: TransactionInfo,
    ) {
        let id = transaction.id();
        let mut st = self.state.borrow_mut();
        let (can_add, _) = Self::can_add_writers_locked(&st);
        assert!(can_add, "Writers::AddTransaction: cannot add writers");
        assert!(!st.all_writers.contains_key(&id), "already a member");

        // Set truncation related information.
        st.response_info_truncation = info.response_info.clone();
        st.should_keep_entry =
            is_valid_response_for_writer(info.partial.is_some(), &info.response_info);

        if st.all_writers.is_empty() {
            assert_eq!(
                st.parallel_writing_pattern,
                ParallelWritingPattern::None,
                "Writers::AddTransaction: pattern"
            );
            st.parallel_writing_pattern = initial_writing_pattern;
            if initial_writing_pattern != ParallelWritingPattern::Join {
                st.is_exclusive = true;
            }
        } else {
            assert_eq!(
                st.parallel_writing_pattern,
                ParallelWritingPattern::Join,
                "Writers::AddTransaction: pattern"
            );
        }

        if info.partial.is_some() && !info.truncated {
            assert!(!st.partial_do_not_truncate);
            st.partial_do_not_truncate = true;
        }

        st.all_writers.insert(id, WriterSlot { transaction, info });

        st.priority = priority.max(st.priority);
        let new_priority = st.priority;
        drop(st);
        if let Some(network) = self.network_transaction.borrow_mut().as_mut() {
            network.set_priority(new_priority);
        }
    }

    /// `SetNetworkTransaction(transaction, network_transaction)`.
    ///
    /// # Panics
    ///
    /// Panics if `transaction` is not a member, or if a network transaction is
    /// already set (the C++ `DCHECK`s).
    pub fn set_network_transaction(
        &self,
        transaction: &Rc<dyn WriterTransaction>,
        mut network_transaction: Box<dyn HttpTransaction>,
    ) {
        let st = self.state.borrow();
        assert!(st.all_writers.contains_key(&transaction.id()));
        let priority = st.priority;
        drop(st);
        let mut slot = self.network_transaction.borrow_mut();
        assert!(
            slot.is_none(),
            "Writers::SetNetworkTransaction: already set"
        );
        network_transaction.set_priority(priority);
        *slot = Some(network_transaction);
    }

    /// `ResetNetworkTransaction()`. Only for range requests.
    ///
    /// # Panics
    ///
    /// Panics if the writers are not an exclusive partial request (the C++
    /// `DCHECK`s).
    pub fn reset_network_transaction(&self) {
        let st = self.state.borrow();
        assert!(st.is_exclusive);
        assert_eq!(st.all_writers.len(), 1);
        assert!(st
            .all_writers
            .values()
            .all(|slot| slot.info.partial.is_some()));
        drop(st);
        *self.network_transaction.borrow_mut() = None;
    }

    /// `RemoveTransaction(transaction, success)`.
    pub fn remove_transaction(&self, transaction: &Rc<dyn WriterTransaction>, success: bool) {
        self.erase_transaction(transaction.id(), OK);

        let mut success = success;
        {
            let mut st = self.state.borrow_mut();
            if !st.all_writers.is_empty() {
                return;
            }
            if st.compressing_for_cache {
                // Removing the last writer while compression is still active
                // means the zstd frame or its stream-0 metadata was not
                // finalized, so doom the entry instead of keeping it.
                success = false;
                st.should_keep_entry = false;
            }
        }
        // `ShouldTruncate` and `TruncateEntry` must not see a borrow.
        let compressing = self.state.borrow().compressing_for_cache;
        if !compressing && !success && self.should_truncate() {
            self.truncate_entry();
        }

        // Destroys the group in the cache.
        let keep = self.state.borrow().should_keep_entry;
        self.cache
            .writers_done_writing_to_entry(self.entry.clone(), success, keep, Vec::new());
    }

    /// `UpdatePriority()`: the priority is the highest of the members.
    pub fn update_priority(&self) {
        let (highest, current) = {
            let st = self.state.borrow();
            let transactions: Vec<Rc<dyn WriterTransaction>> = st
                .all_writers
                .values()
                .map(|slot| slot.transaction.clone())
                .collect();
            drop(st);
            let highest = transactions
                .iter()
                .fold(MINIMUM_PRIORITY, |acc, tx| tx.priority().max(acc));
            (highest, self.state.borrow().priority)
        };
        if current != highest {
            if let Some(network) = self.network_transaction.borrow_mut().as_mut() {
                network.set_priority(highest);
            }
            self.state.borrow_mut().priority = highest;
        }
    }

    /// `IsEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.state.borrow().all_writers.is_empty()
    }

    /// `HasTransaction(transaction)`.
    pub fn has_transaction(&self, transaction: &dyn CacheTransaction) -> bool {
        self.state
            .borrow()
            .all_writers
            .contains_key(&transaction.id())
    }

    /// `ContainsOnlyIdleWriters()`: no transaction is waiting for a read, and
    /// no transaction is reading.
    pub fn contains_only_idle_writers(&self) -> bool {
        let st = self.state.borrow();
        st.waiting_for_read.is_empty() && st.active_transaction.is_none()
    }

    /// `CanAddWriters(reason)`. Returns the answer and the pattern to give as
    /// the reason.
    pub fn can_add_writers(&self) -> (bool, ParallelWritingPattern) {
        Self::can_add_writers_locked(&self.state.borrow())
    }

    fn can_add_writers_locked(st: &WritersState) -> (bool, ParallelWritingPattern) {
        let reason = st.parallel_writing_pattern;
        if st.all_writers.is_empty() {
            return (true, reason);
        }
        (!st.is_exclusive && !st.network_read_only, reason)
    }

    /// `IsExclusive()`.
    pub fn is_exclusive(&self) -> bool {
        self.state.borrow().is_exclusive
    }

    /// Whether a network transaction is set. `network_transaction()` in C++.
    pub fn has_network_transaction(&self) -> bool {
        self.network_transaction.borrow().is_some()
    }

    /// Runs `f` on the network transaction, if there is one.
    pub fn with_network_transaction<R>(
        &self,
        f: impl FnOnce(&dyn HttpTransaction) -> R,
    ) -> Option<R> {
        let network = self.network_transaction.borrow();
        network.as_deref().map(f)
    }

    /// `CloseConnectionOnDestruction()`.
    pub fn close_connection_on_destruction(&self) {
        if let Some(network) = self.network_transaction.borrow_mut().as_mut() {
            network.close_connection_on_destruction();
        }
    }

    /// `GetLoadState()`: the load state of the network transaction, or idle.
    pub fn get_load_state(&self) -> LoadState {
        match self.network_transaction.borrow().as_deref() {
            Some(network) => network.get_load_state(),
            None => LoadState::Idle,
        }
    }

    /// `network_read_only()`.
    pub fn network_read_only(&self) -> bool {
        self.state.borrow().network_read_only
    }

    /// `compressing_for_cache()`: true if the body is compressed for the cache.
    pub fn compressing_for_cache(&self) -> bool {
        self.state.borrow().compressing_for_cache
    }

    /// `did_use_shared_dictionary()` of `response_info_truncation_`.
    pub fn did_use_shared_dictionary(&self) -> bool {
        self.state
            .borrow()
            .response_info_truncation
            .did_use_shared_dictionary
    }

    /// `BlockCompression()`.
    ///
    /// # Panics
    ///
    /// Panics if compression is active (`CHECK(!compressing_for_cache_)`).
    pub fn block_compression(&self) {
        let mut st = self.state.borrow_mut();
        assert!(
            !st.compressing_for_cache,
            "BlockCompression while compressing"
        );
        st.compression_blocked = true;
    }

    /// `CanJoin()`: false once compression has started and data was given.
    pub fn can_join(&self) -> bool {
        let st = self.state.borrow();
        if st.compressing_for_cache {
            return st
                .compressor
                .as_ref()
                .is_some_and(|compressor| compressor.total_input_bytes() == 0);
        }
        true
    }

    /// `GetTransactionsCount()`.
    pub fn get_transactions_count(&self) -> usize {
        self.state.borrow().all_writers.len()
    }

    /// `priority()`: the highest priority of the members.
    pub fn priority(&self) -> RequestPriority {
        self.state.borrow().priority
    }

    /// `EraseTransaction(transaction, result)`. The transaction must be a
    /// member.
    fn erase_transaction(&self, id: u64, result: i32) {
        let transaction = {
            let st = self.state.borrow();
            let Some(slot) = st.all_writers.get(&id) else {
                panic!("EraseTransaction: not a member");
            };
            slot.transaction.clone()
        };
        transaction.writer_about_to_be_removed_from_entry(result);

        let reset_network = {
            let mut st = self.state.borrow_mut();
            st.all_writers.remove(&id);
            // This handles the case where all transactions are removed before
            // Read is invoked. The network transaction must be destroyed before
            // its consumer, since its request info belongs to the consumer.
            st.all_writers.is_empty() && st.next_state == State::None
        };
        if reset_network {
            *self.network_transaction.borrow_mut() = None;
        } else {
            self.update_priority();
        }

        let mut st = self.state.borrow_mut();
        if st.active_transaction == Some(id) {
            st.active_transaction = None;
        } else {
            // If waiting for read, remove it from the map.
            st.waiting_for_read.remove(&id);
        }
    }

    /// `ProcessFailure(error)`. Notifies the waiting transactions, and removes
    /// the idle writers.
    fn process_failure(&self, error: i32) {
        // Tasks will be posted for all the transactions.
        self.complete_waiting_for_read_transactions(error);
        // Idle readers should fail when Read is invoked on them.
        self.remove_idle_writers(error);
    }

    /// `TruncateEntry()`. Writes the response headers with the truncated flag.
    fn truncate_entry(&self) {
        debug_assert!(self.should_truncate());
        let pickle = {
            let st = self.state.borrow();
            st.response_info_truncation.make_pickle(
                self.deps.response_info_deps(),
                /*skip_transient_headers=*/ true,
                /*response_truncated=*/ true,
            )
        };
        let data = PickledIOBuffer::new(pickle.as_bytes());
        let len = i32::try_from(data.span().len()).unwrap_or(i32::MAX);
        self.state.borrow_mut().io_buf_len = len;
        self.write_entry_data(RESPONSE_INFO_INDEX, 0, Rc::new(data), len, true);
    }

    /// `UpdateEncodedBodySizeInCacheEntry()`. Stores the encoded body size of
    /// a shared dictionary response.
    fn update_encoded_body_size_in_cache_entry(&self) {
        let encoded = {
            let network = self.network_transaction.borrow();
            let Some(network) = network.as_deref() else {
                return;
            };
            // Only the shared dictionary responses are stored with their
            // on-the-wire size. Other content encodings are decompressed after
            // the cache, so the cached size already matches.
            if !self
                .state
                .borrow()
                .response_info_truncation
                .did_use_shared_dictionary
            {
                return;
            }
            network.get_received_body_bytes()
        };
        if encoded == 0 {
            return;
        }
        let pickle = {
            let mut st = self.state.borrow_mut();
            st.response_info_truncation.encoded_body_size = Some(encoded);
            st.response_info_truncation.make_pickle(
                self.deps.response_info_deps(),
                /*skip_transient_headers=*/ true,
                /*response_truncated=*/ false,
            )
        };
        let data = PickledIOBuffer::new(pickle.as_bytes());
        let len = i32::try_from(data.span().len()).unwrap_or(i32::MAX);
        self.state.borrow_mut().io_buf_len = len;
        self.write_entry_data(RESPONSE_INFO_INDEX, 0, Rc::new(data), len, true);
    }

    /// `ShouldTruncate()`. Returns true if it is worth marking the entry as
    /// truncated.
    fn should_truncate(&self) -> bool {
        // A partial zstd frame is undecodable. Doom rather than truncate.
        if self.state.borrow().compressing_for_cache {
            self.state.borrow_mut().should_keep_entry = false;
            return false;
        }

        // Don't set the flag for sparse entries or for entries that cannot be
        // resumed.
        {
            let st = self.state.borrow();
            if !st.should_keep_entry || st.partial_do_not_truncate {
                return false;
            }
        }

        // Check the response headers for strong validators. The content length
        // was already fixed by `PartialData::ResponseHeadersOK` for a 206.
        let headers = self.state.borrow().response_info_truncation.headers.clone();
        let Some(headers) = headers else {
            // Without headers, nothing can be checked.
            self.state.borrow_mut().should_keep_entry = false;
            return false;
        };
        let content_length = headers.get_content_length();
        let strong = headers.has_strong_validators(self.deps.response_headers_deps());
        if content_length.is_none_or(|length| length == 0)
            || headers.has_header_value(b"Accept-Ranges", b"none")
            || !strong
        {
            self.state.borrow_mut().should_keep_entry = false;
            return false;
        }
        let Some(content_length) = content_length else {
            return false;
        };

        // Double check that there is something worth keeping.
        let current_size = self.entry_data_size(RESPONSE_CONTENT_INDEX);
        if current_size == 0 {
            self.state.borrow_mut().should_keep_entry = false;
            return false;
        }

        if headers.has_header(b"Content-Encoding") {
            self.state.borrow_mut().should_keep_entry = false;
            return false;
        }

        match u64::try_from(current_size) {
            Ok(current) => content_length > current,
            Err(_) => false,
        }
    }

    /// `GetPartial()`: the range state of the active transaction.
    fn get_partial(&self) -> Option<Rc<RefCell<PartialData>>> {
        let st = self.state.borrow();
        let active = st.active_transaction?;
        st.all_writers
            .get(&active)
            .and_then(|slot| slot.info.partial.clone())
    }

    /// `DoLoop(result)`: runs the state machine until it waits for IO or
    /// finishes. Resets and calls the callback on exit, unless the result is
    /// `ERR_IO_PENDING`.
    fn do_loop(&self, result: i32) -> i32 {
        // Keeps the group alive until the loop ends, since a callback may drop
        // the last other owner.
        let Some(me) = self.weak_self.upgrade() else {
            return result;
        };
        let mut rv = result;
        loop {
            let state = {
                let mut st = self.state.borrow_mut();
                let state = st.next_state;
                st.next_state = State::Unset;
                state
            };
            rv = match state {
                State::NetworkRead => self.do_network_read(),
                State::NetworkReadComplete => self.do_network_read_complete(rv),
                State::CacheWriteData => self.do_cache_write_data(rv),
                State::CacheWriteDataComplete => self.do_cache_write_data_complete(rv),
                State::CacheWriteCompressedFinalize => self.do_cache_write_compressed_finalize(rv),
                State::CacheWriteCompressedFinalizeComplete => {
                    self.do_cache_write_compressed_finalize_complete(rv)
                }
                State::CacheWriteCompressedMetadata => self.do_cache_write_compressed_metadata(),
                State::CacheWriteCompressedMetadataComplete => {
                    self.do_cache_write_compressed_metadata_complete(rv)
                }
                State::Unset => panic!("Writers::DoLoop: bad state"),
                State::None => rv,
            };
            let next = self.state.borrow().next_state;
            if next == State::None || rv == ERR_IO_PENDING {
                break;
            }
        }

        if self.state.borrow().next_state != State::None {
            if rv != ERR_IO_PENDING {
                let callback = self.state.borrow_mut().callback.take();
                if let Some(callback) = callback {
                    callback(rv);
                }
            }
            return rv;
        }

        // Save the callback, since the group may be ended by the cache callback.
        let callback = {
            let mut st = self.state.borrow_mut();
            let callback = st.callback.take();
            st.read_buf = None;
            callback
        };
        let cache_callback = self.state.borrow_mut().cache_callback.take();
        if let Some(cache_callback) = cache_callback {
            cache_callback();
        }
        if rv != ERR_IO_PENDING {
            if let Some(callback) = callback {
                callback(rv);
            }
        }
        drop(me);
        rv
    }

    /// `DoNetworkRead()`.
    fn do_network_read(&self) -> i32 {
        self.state.borrow_mut().next_state = State::NetworkReadComplete;
        let buf = self.state.borrow().read_buf.clone();
        let len = self.state.borrow().io_buf_len;
        let io_callback = self.io_callback();
        let mut network = self.network_transaction.borrow_mut();
        // This is a partial mitigation for crbug.com/40089413. When reading
        // from the network, a valid network transaction must be always
        // available.
        match (network.as_mut(), buf) {
            (Some(network), Some(buf)) => network.read(buf, len, io_callback),
            _ => ERR_FAILED,
        }
    }

    /// `DoNetworkReadComplete(result)`.
    fn do_network_read_complete(&self, result: i32) -> i32 {
        let partial = self.get_partial();
        let mut result = result;
        if result > 0 {
            if let Some(partial) = partial {
                if !partial.borrow().is_network_read_ok(result) {
                    result = ERR_CONTENT_LENGTH_MISMATCH;
                }
            }
        }

        if result < 0 {
            self.state.borrow_mut().next_state = State::None;
            self.on_network_read_failure(result);
            return result;
        }

        self.state.borrow_mut().next_state = State::CacheWriteData;
        result
    }

    /// `OnNetworkReadFailure(result)`.
    fn on_network_read_failure(&self, result: i32) {
        self.process_failure(result);

        let active = self.state.borrow().active_transaction;
        if let Some(active) = active {
            self.erase_transaction(active, result);
        }
        self.state.borrow_mut().active_transaction = None;

        if self.should_truncate() {
            self.truncate_entry();
        }

        self.set_cache_callback(false, Vec::new());
    }

    /// `DoCacheWriteData(num_bytes)`.
    fn do_cache_write_data(&self, num_bytes: i32) -> i32 {
        {
            let mut st = self.state.borrow_mut();
            st.next_state = State::CacheWriteDataComplete;
            st.write_len = num_bytes;
            if num_bytes == 0 || st.network_read_only {
                if st.compressing_for_cache {
                    st.compressed_write_len = 0;
                }
                return num_bytes;
            }
        }

        let current_size = self.entry_data_size(RESPONSE_CONTENT_INDEX);
        let Some(buf) = self.state.borrow().read_buf.clone() else {
            return ERR_FAILED;
        };

        let Some(partial) = self.get_partial() else {
            self.state.borrow_mut().last_disk_cache_access_start_time = Some(self.deps.now_ticks());

            // On the first data chunk, decide whether to compress. Require a
            // single writer and no prior concurrent stream-0 write, to prevent
            // parallel writer corruption or stream-0 races.
            let start_compression = {
                let st = self.state.borrow();
                current_size == 0
                    && !st.compressing_for_cache
                    && st.compressor.is_none()
                    && !st.compression_blocked
                    && st.all_writers.len() == 1
            };
            if start_compression && self.should_compress_for_cache() {
                self.init_compression();
            }

            let compressing = self.state.borrow().compressing_for_cache;
            return if compressing {
                self.compress_and_write_block(num_bytes, current_size)
            } else {
                self.write_entry_data_with_callback(
                    RESPONSE_CONTENT_INDEX,
                    current_size,
                    buf,
                    num_bytes,
                    self.io_callback(),
                    true,
                )
            };
        };

        // A range request writes through its own state.
        let mut io_callback = Some(self.io_callback());
        let mut rv = 0;
        self.with_disk_entry(&mut |entry| {
            if let Some(callback) = io_callback.take() {
                rv = partial
                    .borrow_mut()
                    .cache_write(entry, buf.clone(), num_bytes, callback);
            }
        });
        rv
    }

    /// `DoCacheWriteDataComplete(result)`.
    fn do_cache_write_data_complete(&self, result: i32) -> i32 {
        let (expected, write_len) = {
            let st = self.state.borrow();
            debug_assert!(!st.all_writers.is_empty());
            debug_assert!(st.write_len >= 0);
            let expected = if st.compressing_for_cache {
                st.compressed_write_len
            } else {
                st.write_len
            };
            (expected, st.write_len)
        };
        if result != expected {
            self.state.borrow_mut().next_state = State::None;
            // Note that it is possible for a cache write to fail if the size of
            // the file exceeds the per-file limit. `active_transaction` can
            // continue reading from the network: the saved `write_len` is
            // returned, because the failure may end this group.
            self.on_cache_write_failure();
            return write_len;
        }

        // Time the disk write for the active transaction that is not a range
        // request.
        let timing = {
            let st = self.state.borrow();
            match (st.last_disk_cache_access_start_time, st.active_transaction) {
                (Some(start), Some(active)) => st
                    .all_writers
                    .get(&active)
                    .filter(|slot| slot.info.partial.is_none())
                    .map(|slot| (slot.transaction.clone(), start)),
                _ => None,
            }
        };
        if let Some((transaction, start)) = timing {
            transaction.add_disk_cache_write_time(self.deps.now_ticks() - start);
            self.state.borrow_mut().last_disk_cache_access_start_time = None;
        }

        self.state.borrow_mut().next_state = State::None;
        self.on_data_received(write_len);

        // If OnDataReceived started the compressed-finalize state machine, let
        // DoLoop continue with those states. The finalize path returns the
        // write length when it is complete.
        if self.state.borrow().next_state != State::None {
            return OK;
        }
        write_len
    }

    /// `OnDataReceived(result)`.
    fn on_data_received(&self, result: i32) {
        debug_assert!(!self.state.borrow().all_writers.is_empty());

        let is_partial = {
            let st = self.state.borrow();
            st.active_transaction
                .and_then(|active| st.all_writers.get(&active))
                .is_some_and(|slot| slot.info.partial.is_some())
        };

        // A partial transaction processes the result itself. Its headers and
        // body state machines may both have to run for the next range.
        if is_partial {
            self.state.borrow_mut().active_transaction = None;
            return;
        }

        if result == 0 {
            // Check whether the response is complete. If it is not, the entry is
            // marked as truncated in `OnNetworkReadFailure`. For a shared
            // dictionary response, Content-Length is the wire size, while the
            // cache stores the decompressed body, so the wire bytes received are
            // compared instead.
            let compressing = self.state.borrow().compressing_for_cache;
            let network_bytes =
                self.with_network_transaction(|network| network.get_received_body_bytes());
            let content_length = self
                .with_network_transaction(|network| {
                    network
                        .get_response_info()
                        .and_then(|info| info.headers.as_ref())
                        .and_then(|headers| headers.get_content_length())
                })
                .flatten();
            let bytes_received = if compressing {
                network_bytes.unwrap_or(0)
            } else {
                self.entry_data_size(RESPONSE_CONTENT_INDEX)
            };
            if let Some(length) = content_length {
                // `static_cast<int64_t>`: the value is taken as the C++ cast gives it.
                if (length as i64) > bytes_received {
                    self.on_network_read_failure(result);
                    return;
                }
            }

            // If compressing, finalize the zstd frame and persist the metadata
            // before completing. The EOF cleanup runs after the frame is flushed.
            if compressing {
                self.state.borrow_mut().next_state = State::CacheWriteCompressedFinalize;
                return;
            }

            // Store the original encoded body size in the cached response info,
            // so that later reads from the cache can report it. Skip this if
            // caching was stopped, or a concurrent non-writer already updated
            // stream 0.
            let skip = {
                let st = self.state.borrow();
                st.network_read_only || st.compression_blocked
            };
            if !skip {
                self.update_encoded_body_size_in_cache_entry();
            }

            self.complete_writing_and_notify_transactions();
            return;
        }

        // Notify the waiting transactions. Tasks are posted for all of them.
        let write_len = self.state.borrow().write_len;
        self.complete_waiting_for_read_transactions(write_len);
        self.state.borrow_mut().active_transaction = None;
    }

    /// `OnCacheWriteFailure()`.
    fn on_cache_write_failure(&self) {
        self.process_failure(ERR_CACHE_WRITE_FAILURE);

        // Now the writers only read from the network.
        let empty = {
            let mut st = self.state.borrow_mut();
            st.network_read_only = true;
            st.compressor = None;
            st.compressing_for_cache = false;
            st.active_transaction = None;
            st.should_keep_entry = false;
            st.all_writers.is_empty()
        };
        if empty {
            self.set_cache_callback(false, Vec::new());
        } else {
            self.cache
                .writers_doom_entry_restart_transactions(self.entry.clone());
        }
    }

    /// `CompleteWaitingForReadTransactions(result)`. Copies the data into the
    /// buffers of the waiting transactions, and posts their callbacks.
    fn complete_waiting_for_read_transactions(&self, result: i32) {
        let ids: Vec<u64> = self
            .state
            .borrow()
            .waiting_for_read
            .keys()
            .copied()
            .collect();
        for id in ids {
            let (mut waiting, source) = {
                let mut st = self.state.borrow_mut();
                let Some(waiting) = st.waiting_for_read.remove(&id) else {
                    continue;
                };
                (waiting, st.read_buf.clone())
            };

            let mut callback_result = result;
            if result >= 0 {
                // Save the data in the waiting transaction's read buffer.
                let write_len = waiting.read_buf_len.min(result);
                waiting.write_len = write_len;
                let count = usize::try_from(write_len).unwrap_or(0);
                let copied = match source {
                    // An empty copy is always done. A buffer that does not
                    // take the data cannot give it, so the read fails.
                    _ if count == 0 => true,
                    Some(source) => waiting.read_buf.fill(source.first(count)),
                    None => false,
                };
                callback_result = if copied { write_len } else { ERR_FAILED };
            }

            // Post the task that notifies the transaction.
            let callback = waiting.callback;
            self.deps
                .post_task(Box::new(move || callback(callback_result)));

            // A response that is complete, or failed, removes the transaction.
            if result <= 0 {
                self.erase_transaction(id, result);
            }
        }
    }

    /// `RemoveIdleWriters(result)`. Removes the members that are not the active
    /// transaction.
    fn remove_idle_writers(&self, result: i32) {
        debug_assert!(self.state.borrow().waiting_for_read.is_empty());
        let ids: Vec<u64> = {
            let st = self.state.borrow();
            st.all_writers
                .keys()
                .copied()
                .filter(|id| st.active_transaction != Some(*id))
                .collect()
        };
        for id in ids {
            if self.state.borrow().all_writers.contains_key(&id) {
                self.erase_transaction(id, result);
            }
        }
    }

    /// `SetCacheCallback(success, make_readers)`. The cache call runs at the
    /// end of `DoLoop`.
    fn set_cache_callback(&self, success: bool, make_readers: Vec<Rc<dyn WriterTransaction>>) {
        let cache = self.cache.clone();
        let entry = self.entry.clone();
        let mut st = self.state.borrow_mut();
        assert!(st.cache_callback.is_none(), "SetCacheCallback: already set");
        let should_keep_entry = st.should_keep_entry;
        st.cache_callback = Some(Box::new(move || {
            cache.writers_done_writing_to_entry(entry, success, should_keep_entry, make_readers);
        }));
    }

    /// `ShouldCompressForCache()`: the zstd compression of the cache is on for
    /// shared dictionary responses only, and not for standard transport
    /// encodings.
    fn should_compress_for_cache(&self) -> bool {
        if !self.deps.is_feature_enabled(&HTTP_CACHE_ZSTD_COMPRESSION) {
            return false;
        }
        if !self.deps.is_feature_enabled(&HTTP_CACHE_ZSTD_DECOMPRESSION) {
            return false;
        }
        let st = self.state.borrow();
        if !st.response_info_truncation.did_use_shared_dictionary {
            return false;
        }
        // Content-Encoding dcb or dcz is fine: the shared dictionary layer
        // decoded the body already. Reject only the standard transport
        // encodings, to avoid double compression.
        let content_encoding = st
            .response_info_truncation
            .headers
            .as_ref()
            .and_then(|headers| headers.get_normalized_header(b"Content-Encoding"));
        !matches!(
            content_encoding,
            Some(encoding)
                if encoding != SHARED_BROTLI_CONTENT_ENCODING_NAME
                    && encoding != SHARED_ZSTD_CONTENT_ENCODING_NAME
        )
    }

    /// `InitCompression()`. Creates the compressor. On failure, the write goes
    /// on uncompressed.
    fn init_compression(&self) {
        let mut compressor = self.deps.create_compressor();
        if !compressor.init() {
            self.state.borrow_mut().compressor = None;
            return;
        }
        if let Some(max_size) = self.cache.compression_max_size_for_testing() {
            compressor.set_max_uncompressed_size_for_testing(max_size);
        }
        let mut st = self.state.borrow_mut();
        st.compressor = Some(compressor);
        st.compressing_for_cache = true;
    }

    /// `CompressAndWriteBlock(num_bytes, current_size, io_callback)`.
    fn compress_and_write_block(&self, num_bytes: i32, current_size: i64) -> i32 {
        let (compressed, output) = {
            let mut st = self.state.borrow_mut();
            let Some(source) = st.read_buf.clone() else {
                return ERR_FAILED;
            };
            let count = usize::try_from(num_bytes).unwrap_or(0);
            let Some(compressor) = st.compressor.as_mut() else {
                panic!("CompressAndWriteBlock: CHECK(compressor_) failed");
            };
            let compressed =
                compressor.compress(source.first(count), /*is_last_chunk=*/ false);
            if compressed < 0 {
                return ERR_CACHE_WRITE_FAILURE;
            }
            if compressed == 0 {
                st.compressed_write_len = 0;
                return 0;
            }
            let output = compressor.output_buffer();
            st.compressed_write_len = compressed;
            (compressed, output)
        };
        self.write_entry_data_with_callback(
            RESPONSE_CONTENT_INDEX,
            current_size,
            output,
            compressed,
            self.io_callback(),
            true,
        )
    }

    /// `DoCacheWriteCompressedFinalize(result)`.
    fn do_cache_write_compressed_finalize(&self, result: i32) -> i32 {
        debug_assert_eq!(result, OK);

        // `StopCaching()` may have run during a prior async disk write, which
        // reset the compressor. The entry is already doomed; clean up.
        if self.state.borrow().compressor.is_none() {
            return self.abort_write();
        }
        self.state.borrow_mut().next_state = State::CacheWriteCompressedFinalizeComplete;

        let (remaining, output, length) = {
            let mut st = self.state.borrow_mut();
            let Some(compressor) = st.compressor.as_mut() else {
                panic!("DoCacheWriteCompressedFinalize: CHECK(compressor_) failed");
            };
            let remaining = compressor.finalize();
            if remaining < 0 {
                return ERR_CACHE_WRITE_FAILURE;
            }
            let length = compressor.output_length();
            let output = compressor.output_buffer();
            st.finalize_remaining = remaining;
            let length = checked_int(length);
            st.compressed_write_len = length;
            (remaining, output, length)
        };
        if length == 0 && remaining == 0 {
            return OK;
        }

        let current_size = self.entry_data_size(RESPONSE_CONTENT_INDEX);
        self.write_entry_data_with_callback(
            RESPONSE_CONTENT_INDEX,
            current_size,
            output,
            length,
            self.io_callback(),
            true,
        )
    }

    /// `DoCacheWriteCompressedFinalizeComplete(result)`.
    fn do_cache_write_compressed_finalize_complete(&self, result: i32) -> i32 {
        debug_assert!(!self.state.borrow().all_writers.is_empty());

        if result != self.state.borrow().compressed_write_len {
            // The finalize write failed, but the download itself completed.
            // The entry is doomed, and the consumer gets success.
            return self.abort_write();
        }

        // `StopCaching()` may have run during the async disk write.
        if self.state.borrow().compressor.is_none() {
            return self.abort_write();
        }

        // If zstd still has more output to flush, loop back.
        let more_output = self.state.borrow().finalize_remaining > 0;
        if more_output {
            let rounds = {
                let mut st = self.state.borrow_mut();
                st.finalize_rounds += 1;
                st.finalize_rounds
            };
            if rounds > MAX_FINALIZE_ROUNDS {
                // The finalization does not end. Give up on the entry.
                return self.abort_write();
            }
            self.state.borrow_mut().next_state = State::CacheWriteCompressedFinalize;
            return OK;
        }

        // The frame is complete. Persist the uncompressed size and the encoded
        // body size in one awaited disk write.
        self.update_response_info_for_compression();
        let mut st = self.state.borrow_mut();
        st.compressor = None;
        st.next_state = State::CacheWriteCompressedMetadata;
        OK
    }

    /// `UpdateResponseInfoForCompression()`. Prepares the metadata buffer.
    /// The write is done by `DoCacheWriteCompressedMetadata`.
    fn update_response_info_for_compression(&self) {
        let total = {
            let st = self.state.borrow();
            match st.compressor.as_ref() {
                Some(compressor) => compressor.total_input_bytes(),
                None => panic!("UpdateResponseInfoForCompression: CHECK(compressor_) failed"),
            }
        };
        self.state
            .borrow_mut()
            .response_info_truncation
            .zstd_uncompressed_body_size = Some(total);

        // Also set the encoded body size, so no second metadata write is needed.
        if let Some(encoded) =
            self.with_network_transaction(|network| network.get_received_body_bytes())
        {
            if encoded != 0 {
                self.state
                    .borrow_mut()
                    .response_info_truncation
                    .encoded_body_size = Some(encoded);
            }
        }

        let pickle = self.state.borrow().response_info_truncation.make_pickle(
            self.deps.response_info_deps(),
            /*skip_transient_headers=*/ true,
            /*response_truncated=*/ false,
        );
        let data = PickledIOBuffer::new(pickle.as_bytes());
        let len = checked_int(data.span().len());
        let mut st = self.state.borrow_mut();
        st.metadata_buf = Some(Rc::new(data));
        st.metadata_buf_len = len;
    }

    /// `DoCacheWriteCompressedMetadata()`.
    fn do_cache_write_compressed_metadata(&self) -> i32 {
        let (buf, len) = {
            let mut st = self.state.borrow_mut();
            st.next_state = State::CacheWriteCompressedMetadataComplete;
            (st.metadata_buf.clone(), st.metadata_buf_len)
        };
        let Some(buf) = buf else {
            debug_assert!(false, "DoCacheWriteCompressedMetadata: no metadata");
            return ERR_FAILED;
        };
        self.write_entry_data_with_callback(
            RESPONSE_INFO_INDEX,
            0,
            buf,
            len,
            self.io_callback(),
            true,
        )
    }

    /// `DoCacheWriteCompressedMetadataComplete(result)`.
    fn do_cache_write_compressed_metadata_complete(&self, result: i32) -> i32 {
        debug_assert!(!self.state.borrow().all_writers.is_empty());
        let (length, read_only) = {
            let st = self.state.borrow();
            (st.metadata_buf_len, st.network_read_only)
        };
        // A failed metadata write dooms the entry, so that no compressed body
        // is served without its metadata. `StopCaching()` may have doomed it
        // during the write, which also gives success = false.
        if result != length || read_only {
            return self.abort_write();
        }
        {
            let mut st = self.state.borrow_mut();
            st.metadata_buf = None;
            st.next_state = State::None;
        }
        self.complete_writing_and_notify_transactions();
        self.state.borrow().write_len
    }

    /// The end of a write that failed or was stopped. The waiting transactions
    /// are notified, the active transaction is erased, and the cache callback
    /// runs with success = false. Returns the write length.
    fn abort_write(&self) -> i32 {
        let write_len = {
            let mut st = self.state.borrow_mut();
            st.next_state = State::None;
            st.compressor = None;
            st.metadata_buf = None;
            st.should_keep_entry = false;
            st.write_len
        };
        self.complete_waiting_for_read_transactions(write_len);
        let active = self.state.borrow().active_transaction;
        if let Some(active) = active {
            self.erase_transaction(active, OK);
        }
        self.state.borrow_mut().active_transaction = None;
        self.set_cache_callback(false, Vec::new());
        write_len
    }

    /// `CompleteWritingAndNotifyTransactions()`. Ends the write successfully.
    fn complete_writing_and_notify_transactions(&self) {
        debug_assert_eq!(self.state.borrow().next_state, State::None);
        let active = self.state.borrow().active_transaction;
        if let Some(active) = active {
            self.erase_transaction(active, OK);
        }
        self.state.borrow_mut().active_transaction = None;
        let write_len = self.state.borrow().write_len;
        self.complete_waiting_for_read_transactions(write_len);

        assert!(
            self.contains_only_idle_writers(),
            "CompleteWritingAndNotifyTransactions: CHECK(ContainsOnlyIdleWriters()) failed"
        );

        if self.state.borrow().compressing_for_cache {
            // The idle writers have not read the updated metadata, so they
            // cannot become readers. They are erased with ERR_CACHE_RACE, which
            // starts a full restart.
            let ids: Vec<u64> = self.state.borrow().all_writers.keys().copied().collect();
            for id in ids {
                self.erase_transaction(id, ERR_CACHE_RACE);
            }
            // If the entry was doomed in the meantime, clear the keep flag, so the
            // cache restarts the queued transactions as well.
            if self.entry.is_doomed() {
                self.state.borrow_mut().should_keep_entry = false;
            }
            // Otherwise success = false with keep = true makes the cache restart
            // the transactions in the done-headers queue.
            self.set_cache_callback(false, Vec::new());
            return;
        }

        let readers: Vec<Rc<dyn WriterTransaction>> = {
            let mut st = self.state.borrow_mut();
            let readers = st
                .all_writers
                .values()
                .map(|slot| slot.transaction.clone())
                .collect();
            st.all_writers.clear();
            readers
        };
        self.set_cache_callback(true, readers);
    }

    /// `OnIOComplete(result)`.
    fn on_io_complete(&self, result: i32) {
        self.do_loop(result);
    }

    /// The callback that an IO operation of the writers gets. It calls back
    /// into the writers only while they exist (`base::WeakPtr`).
    fn io_callback(&self) -> CompletionOnceCallback {
        let weak = self.weak_self.clone();
        Box::new(move |result| {
            if let Some(writers) = weak.upgrade() {
                writers.on_io_complete(result);
            }
        })
    }

    /// Runs `f` on the disk entry of the active `ActiveEntry`.
    fn with_disk_entry(&self, f: &mut dyn FnMut(&mut dyn Entry)) {
        self.entry.with_disk_entry(f);
    }

    /// The data size of one stream of the disk entry (`GetDataSize`).
    fn entry_data_size(&self, index: usize) -> i64 {
        let mut size = 0;
        self.with_disk_entry(&mut |entry| size = entry.get_data_size(index as i32));
        size
    }

    /// `WriteData(index, offset, buf, len, DoNothing(), truncate)`.
    fn write_entry_data(
        &self,
        index: usize,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        len: i32,
        truncate: bool,
    ) -> i32 {
        self.write_entry_data_with_callback(index, offset, buf, len, Box::new(|_| {}), truncate)
    }

    /// `WriteData(index, offset, buf, len, callback, truncate)` on the disk entry.
    fn write_entry_data_with_callback(
        &self,
        index: usize,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        len: i32,
        callback: CompletionOnceCallback,
        truncate: bool,
    ) -> i32 {
        let mut callback = Some(callback);
        let mut rv = 0;
        self.with_disk_entry(&mut |entry| {
            if let Some(callback) = callback.take() {
                rv = entry.write_data(index as i32, offset, buf.clone(), len, callback, truncate);
            }
        });
        rv
    }
}

/// `base::checked_cast<int>`: a value that does not fit in `int` is a failed CHECK.
///
/// # Panics
///
/// Panics if `value` does not fit in an `i32`.
fn checked_int<T: TryInto<i32>>(value: T) -> i32 {
    match value.try_into() {
        Ok(value) => value,
        Err(_) => panic!("checked_cast<int>: value out of range"),
    }
}

#[cfg(test)]
mod tests;
