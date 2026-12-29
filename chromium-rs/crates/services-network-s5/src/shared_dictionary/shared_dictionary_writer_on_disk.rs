// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_writer_on_disk.{h,cc}`.
//!
//! `SharedDictionaryWriterOnDisk` stores a dictionary in a disk cache entry
//! while it is being received. When all the data is stored, it gives the
//! SHA-256 hash of the data and its size to the finish callback.
//!
//! Differences from the C++:
//! - The C++ class is reference counted, and the callbacks it gives to the
//!   disk cache hold a reference to it. Here the state is an `Rc<RefCell<..>>`,
//!   and the callbacks hold a clone of that `Rc`. The C++ destructor is `Drop`
//!   of the state. It runs when the last handle or pending callback is gone, so
//!   a handle dropped while a callback is pending aborts the writer only when
//!   that callback has run.
//! - The disk cache is held through a `Weak<SharedDictionaryDiskCache>`, which
//!   is the Rust form of `base::WeakPtr`. If it is gone at `initialize`, the
//!   write fails with `kErrorCreateEntryFailed`.
//! - The hash needs a `Primitives` implementation, and the UMA histogram needs
//!   a `Histograms`. Both are passed in, since there is no global for either.
//! - The C++ nested enum `Result` is named `WriterResult` here, because the
//!   Rust `Result` is the standard library's result type.
//! - In `Append`, the `kBeforeInitialize` case has a `debug_assert_ne!`, and
//!   then the data is queued as in the `kInitializing` case.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::token::UnguessableToken;
use crypto_s1::hash::{HashKind, Hasher, SHA256_SIZE};
use crypto_s1::primitives::Primitives;
use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::VectorIOBuffer;
use net_http_s4::disk_cache::{Entry, EntryResult};
use services_network_s3::shared_dictionary_constants::get_dictionary_size_limit;
use services_network_s4::shared_dictionary_writer::SharedDictionaryWriter;

use crate::shared_dictionary::shared_dictionary_disk_cache::{
    split_once, SharedDictionaryDiskCache,
};
use crate::shared_dictionary::shared_dictionary_storage_result::SharedDictionaryStorageResult;

/// `SharedDictionaryWriterOnDisk::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriterResult {
    kSuccess,
    kErrorCreateEntryFailed,
    kErrorWriteDataFailed,
    kErrorAborted,
    kErrorSizeZero,
    kErrorSizeExceedsLimit,
}

/// `SharedDictionaryWriterOnDisk::FinishCallback`: the result, the size, and
/// the SHA-256 hash of the dictionary.
pub type FinishCallback = Box<dyn FnOnce(WriterResult, usize, [u8; SHA256_SIZE])>;

/// The UMA histogram that records the result of a write.
const STORAGE_RESULT_HISTOGRAM: &str = "Net.SharedDictionaryOnDisk.StorageResult";

/// The stream of the disk cache entry that holds the dictionary. It is the
/// stream that the HTTP cache uses for the response body.
const DICTIONARY_STREAM_INDEX: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    BeforeInitialize,
    Initializing,
    Initialized,
    Failed,
}

type Shared = Rc<RefCell<Inner>>;

struct Inner {
    token: UnguessableToken,
    callback: Option<FinishCallback>,
    disk_cache: Weak<SharedDictionaryDiskCache>,
    hasher: Hasher,
    histograms: Histograms,
    total_size: usize,
    written_size: usize,
    state: State,
    entry: Option<Box<dyn Entry>>,
    pending_write_buffers: VecDeque<Vec<u8>>,
    offset: i64,
    finish_called: bool,
    writing_count: usize,
}

/// `SharedDictionaryWriterOnDisk`.
pub struct SharedDictionaryWriterOnDisk {
    inner: Shared,
}

/// `SharedDictionaryWriterOnDisk::OnFailed`, without running the callback. The
/// callback is returned so that the caller can run it after it has released
/// the borrow of the state.
fn fail_inner(inner: &mut Inner, result: WriterResult) -> Option<FinishCallback> {
    debug_assert_ne!(inner.state, State::Failed);
    inner.state = State::Failed;
    let uma_result = match result {
        WriterResult::kErrorCreateEntryFailed => {
            SharedDictionaryStorageResult::kErrorCreateEntryFailed
        }
        WriterResult::kErrorWriteDataFailed => SharedDictionaryStorageResult::kErrorWriteDataFailed,
        WriterResult::kErrorSizeExceedsLimit => {
            SharedDictionaryStorageResult::kErrorSizeExceedsLimit
        }
        WriterResult::kErrorSizeZero => SharedDictionaryStorageResult::kErrorSizeZero,
        WriterResult::kErrorAborted => SharedDictionaryStorageResult::kErrorAborted,
        WriterResult::kSuccess => {
            debug_assert!(false, "OnFailed is not called with kSuccess");
            SharedDictionaryStorageResult::kSuccess
        }
    };
    inner
        .histograms
        .record(STORAGE_RESULT_HISTOGRAM, uma_result as i64);
    inner.pending_write_buffers.clear();
    if let Some(mut entry) = inner.entry.take() {
        entry.doom();
        // Dropping `entry` closes it.
    }
    inner.callback.take()
}

/// `OnFailed`.
fn fail(shared: &Shared, result: WriterResult) {
    let callback = fail_inner(&mut shared.borrow_mut(), result);
    if let Some(callback) = callback {
        callback(result, 0, [0; SHA256_SIZE]);
    }
}

impl Drop for Inner {
    /// `~SharedDictionaryWriterOnDisk`: if the writer has not finished, it
    /// fails with `kErrorAborted`.
    fn drop(&mut self) {
        if self.callback.is_some() {
            if let Some(callback) = fail_inner(self, WriterResult::kErrorAborted) {
                callback(WriterResult::kErrorAborted, 0, [0; SHA256_SIZE]);
            }
        }
    }
}

/// `MaybeFinish`.
fn maybe_finish(shared: &Shared) {
    enum Next {
        Nothing,
        Fail,
        Finish(FinishCallback, usize, [u8; SHA256_SIZE]),
    }
    let next = {
        let mut inner = shared.borrow_mut();
        if inner.writing_count != 0
            || !inner.finish_called
            || inner.callback.is_none()
            || !inner.pending_write_buffers.is_empty()
            || inner.state != State::Initialized
        {
            Next::Nothing
        } else if inner.total_size == 0 {
            Next::Fail
        } else {
            // `entry_.reset()`: the entry is closed.
            inner.entry = None;
            debug_assert_eq!(inner.written_size, inner.total_size);
            let mut digest = [0u8; SHA256_SIZE];
            inner.hasher.finish(&mut digest);
            match inner.callback.take() {
                Some(callback) => Next::Finish(callback, inner.total_size, digest),
                None => Next::Nothing,
            }
        }
    };
    match next {
        Next::Nothing => {}
        Next::Fail => fail(shared, WriterResult::kErrorSizeZero),
        Next::Finish(callback, size, digest) => callback(WriterResult::kSuccess, size, digest),
    }
}

/// `OnWrittenData`.
fn on_written_data(shared: &Shared, expected_result: usize, result: i32) {
    {
        let inner = shared.borrow();
        debug_assert!(!matches!(
            inner.state,
            State::BeforeInitialize | State::Initializing
        ));
        if inner.state != State::Initialized {
            debug_assert_eq!(inner.state, State::Failed);
            return;
        }
    }
    if usize::try_from(result).ok() != Some(expected_result) {
        fail(shared, WriterResult::kErrorWriteDataFailed);
        return;
    }
    {
        let mut inner = shared.borrow_mut();
        inner.written_size += expected_result;
        inner.writing_count -= 1;
    }
    maybe_finish(shared);
}

/// `WriteData`. `data` is written at the current offset of the entry.
fn write_data(shared: &Shared, data: Vec<u8>) {
    let (result, second) = {
        let mut inner = shared.borrow_mut();
        debug_assert!(!matches!(
            inner.state,
            State::BeforeInitialize | State::Initializing
        ));
        if inner.state != State::Initialized {
            debug_assert_eq!(inner.state, State::Failed);
            return;
        }
        let len = data.len();
        let len_i64 = i64::try_from(len).unwrap_or(i64::MAX);
        inner.offset += len_i64;
        inner.writing_count += 1;
        let start = inner.offset - len_i64;
        let keep_alive = Rc::clone(shared);
        let (first, second) = split_once(Box::new(move |result: i32| {
            on_written_data(&keep_alive, len, result);
        }));
        let Some(entry) = inner.entry.as_mut() else {
            debug_assert!(false, "an initialized writer has an entry");
            return;
        };
        let buffer = Rc::new(VectorIOBuffer::new(data));
        let result = entry.write_data(
            DICTIONARY_STREAM_INDEX,
            start,
            buffer,
            i32::try_from(len).unwrap_or(i32::MAX),
            first,
            false,
        );
        (result, second)
    };
    if result != ERR_IO_PENDING {
        second(result);
    }
}

/// `OnEntry`.
fn on_entry(shared: &Shared, mut result: EntryResult) {
    {
        let inner = shared.borrow();
        if inner.state != State::Initializing {
            debug_assert_eq!(inner.state, State::Failed);
            return;
        }
    }
    if result.net_error() != OK {
        fail(shared, WriterResult::kErrorCreateEntryFailed);
        return;
    }
    let is_empty = {
        let mut inner = shared.borrow_mut();
        inner.state = State::Initialized;
        inner.entry = result.release_entry();
        inner.pending_write_buffers.is_empty()
    };
    if is_empty {
        maybe_finish(shared);
        return;
    }
    loop {
        let next = shared.borrow_mut().pending_write_buffers.pop_front();
        match next {
            Some(buffer) => write_data(shared, buffer),
            None => break,
        }
    }
}

impl SharedDictionaryWriterOnDisk {
    /// `SharedDictionaryWriterOnDisk(token, callback, disk_cache)`.
    pub fn new(
        token: UnguessableToken,
        callback: FinishCallback,
        disk_cache: Weak<SharedDictionaryDiskCache>,
        primitives: &dyn Primitives,
        histograms: Histograms,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                token,
                callback: Some(callback),
                disk_cache,
                hasher: Hasher::new(primitives, HashKind::Sha256),
                histograms,
                total_size: 0,
                written_size: 0,
                state: State::BeforeInitialize,
                entry: None,
                pending_write_buffers: VecDeque::new(),
                offset: 0,
                finish_called: false,
                writing_count: 0,
            })),
        }
    }

    /// `Initialize`: opens or creates the disk cache entry for the token.
    pub fn initialize(&self) {
        let (key, disk_cache) = {
            let mut inner = self.inner.borrow_mut();
            debug_assert_eq!(inner.state, State::BeforeInitialize);
            inner.state = State::Initializing;
            (inner.token.token().to_string(), inner.disk_cache.upgrade())
        };
        let Some(disk_cache) = disk_cache else {
            fail(&self.inner, WriterResult::kErrorCreateEntryFailed);
            return;
        };
        let keep_alive = Rc::clone(&self.inner);
        let (first, second) = split_once(Box::new(move |result: EntryResult| {
            on_entry(&keep_alive, result);
        }));
        let result = disk_cache.open_or_create_entry(&key, true, first);
        if result.net_error() != ERR_IO_PENDING {
            second(result);
        }
    }
}

impl SharedDictionaryWriter for SharedDictionaryWriterOnDisk {
    /// `Append`.
    fn Append(&mut self, data: &[u8]) {
        debug_assert!(!data.is_empty());
        if self.inner.borrow().state == State::Failed {
            return;
        }
        let total_size = {
            let inner = self.inner.borrow();
            inner.total_size.saturating_add(data.len())
        };
        if total_size > get_dictionary_size_limit() {
            fail(&self.inner, WriterResult::kErrorSizeExceedsLimit);
            return;
        }
        let state = {
            let mut inner = self.inner.borrow_mut();
            inner.total_size = total_size;
            inner.hasher.update(data);
            inner.state
        };
        match state {
            State::BeforeInitialize | State::Initializing => {
                debug_assert_ne!(state, State::BeforeInitialize);
                self.inner
                    .borrow_mut()
                    .pending_write_buffers
                    .push_back(data.to_vec());
            }
            State::Initialized => write_data(&self.inner, data.to_vec()),
            State::Failed => debug_assert!(false, "Append after a failure returned early"),
        }
    }

    /// `Finish`.
    fn Finish(&mut self) {
        if self.inner.borrow().state == State::Failed {
            return;
        }
        self.inner.borrow_mut().finish_called = true;
        maybe_finish(&self.inner);
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! The C++ tests use mock backends and entries from gmock. These tests use
    //! the scripted backend and entry below. Each test runs the sequence of
    //! calls the C++ test makes, with the same choice between a synchronous and
    //! an asynchronous result.

    use super::*;
    use crate::shared_dictionary::shared_dictionary_disk_cache::CreateBackendFn;
    use crate::shared_dictionary::shared_dictionary_storage_result::SharedDictionaryStorageResult;
    use chromium_base::time::Time;
    use chromium_base::token::SystemRandom;
    use crypto_s1::reference::ReferencePrimitives;
    use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_IO_PENDING, OK};
    use net_base_s2::request_priority::RequestPriority;
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s4::cache_type::CacheType;
    use net_base_s4::io_buffer::IOBuffer;
    use net_http_s4::disk_cache::{
        Backend, BackendIterator, BackendResult, BackendResultCallback, Entry, EntryResult,
        EntryResultCallback, GetEntryCountCallback, RangeResult, RangeResultCallback,
    };
    use services_network_s3::shared_dictionary_constants::set_dictionary_size_limit_for_testing;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::path::Path;

    const TEST_DATA: &[u8] = b"Hello world";
    const TEST_DATA1: &[u8] = b"Hello ";
    const TEST_DATA2: &[u8] = b"world";

    const HISTOGRAM: &str = STORAGE_RESULT_HISTOGRAM;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum BackendMode {
        SyncSuccess,
        SyncFailure,
        AsyncSuccess,
        AsyncFailure,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum EntryMode {
        Sync,
        SyncFailure,
        Async,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum WriteMode {
        /// The write completes with the length of the data.
        Sync,
        /// The write fails at once.
        SyncFailure,
        /// The write completes later, with a callback.
        Async,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct WriteCall {
        index: i32,
        offset: i64,
        data: Vec<u8>,
    }

    /// What the test controls and checks. The backend and entry share it.
    #[derive(Clone, Default)]
    struct Probe {
        backend_callback: Rc<RefCell<Option<BackendResultCallback>>>,
        create_entry_mode: Rc<Cell<Option<EntryMode>>>,
        create_entry_callbacks: Rc<RefCell<VecDeque<EntryResultCallback>>>,
        create_entry_keys: Rc<RefCell<Vec<Vec<u8>>>>,
        write_mode: Rc<Cell<Option<WriteMode>>>,
        write_calls: Rc<RefCell<Vec<WriteCall>>>,
        write_callbacks: Rc<RefCell<VecDeque<CompletionOnceCallback>>>,
        doomed: Rc<Cell<bool>>,
    }

    struct ScriptedBackend {
        probe: Probe,
    }

    struct ScriptedEntry {
        probe: Probe,
    }

    struct NoIterator;

    impl BackendIterator for NoIterator {
        fn open_next_entry(&mut self, _callback: EntryResultCallback) -> EntryResult {
            EntryResult::make_error(ERR_FAILED)
        }
    }

    impl Entry for ScriptedEntry {
        fn doom(&mut self) {
            self.probe.doomed.set(true);
        }
        fn close(&mut self) {}
        fn get_key(&self) -> Vec<u8> {
            Vec::new()
        }
        fn get_last_used(&self) -> Time {
            Time::UNIX_EPOCH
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
            index: i32,
            offset: i64,
            buf: Rc<dyn IOBuffer>,
            buf_len: i32,
            callback: CompletionOnceCallback,
            _truncate: bool,
        ) -> i32 {
            let len = usize::try_from(buf_len).unwrap_or(0);
            self.probe.write_calls.borrow_mut().push(WriteCall {
                index,
                offset,
                data: buf.span().get(..len).unwrap_or(&[]).to_vec(),
            });
            match self.probe.write_mode.get() {
                Some(WriteMode::SyncFailure) => ERR_FAILED,
                Some(WriteMode::Async) => {
                    self.probe.write_callbacks.borrow_mut().push_back(callback);
                    ERR_IO_PENDING
                }
                Some(WriteMode::Sync) | None => buf_len,
            }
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
            RangeResult::from_error(ERR_FAILED)
        }
        fn could_be_sparse(&self) -> bool {
            false
        }
        fn cancel_sparse_io(&mut self) {}
        fn ready_for_sparse_io(&mut self, _callback: CompletionOnceCallback) -> i32 {
            OK
        }
        fn set_last_used_time_for_test(&mut self, _time: Time) {}
    }

    impl Backend for ScriptedBackend {
        fn get_cache_type(&self) -> CacheType {
            CacheType::AppCache
        }
        fn get_entry_count(&self, _callback: GetEntryCountCallback) -> Result<i32, Error> {
            Ok(0)
        }
        fn open_or_create_entry(
            &mut self,
            _key: &[u8],
            _priority: RequestPriority,
            _callback: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_FAILED)
        }
        fn open_entry(
            &mut self,
            _key: &[u8],
            _priority: RequestPriority,
            _callback: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_FAILED)
        }
        fn create_entry(
            &mut self,
            key: &[u8],
            _priority: RequestPriority,
            callback: EntryResultCallback,
        ) -> EntryResult {
            self.probe.create_entry_keys.borrow_mut().push(key.to_vec());
            match self.probe.create_entry_mode.get() {
                Some(EntryMode::SyncFailure) => EntryResult::make_error(ERR_FAILED),
                Some(EntryMode::Async) => {
                    self.probe
                        .create_entry_callbacks
                        .borrow_mut()
                        .push_back(callback);
                    EntryResult::make_error(ERR_IO_PENDING)
                }
                Some(EntryMode::Sync) | None => {
                    EntryResult::make_created(Box::new(ScriptedEntry {
                        probe: self.probe.clone(),
                    }))
                }
            }
        }
        fn doom_entry(
            &mut self,
            _key: &[u8],
            _priority: RequestPriority,
            _callback: CompletionOnceCallback,
        ) -> Error {
            OK
        }
        fn doom_all_entries(&mut self, _callback: CompletionOnceCallback) -> Error {
            OK
        }
        fn doom_entries_between(
            &mut self,
            _initial_time: Time,
            _end_time: Time,
            _callback: CompletionOnceCallback,
        ) -> Error {
            OK
        }
        fn doom_entries_since(
            &mut self,
            _initial_time: Time,
            _callback: CompletionOnceCallback,
        ) -> Error {
            OK
        }
        fn calculate_size_of_all_entries(&mut self, _callback: Box<dyn FnOnce(i64)>) -> i64 {
            0
        }
        fn create_iterator(&mut self) -> Box<dyn BackendIterator> {
            Box::new(NoIterator)
        }
        fn get_stats(&mut self, _stats: &mut Vec<(Vec<u8>, Vec<u8>)>) {}
        fn on_external_cache_hit(&mut self, _key: &[u8]) {}
        fn max_file_size(&self) -> i64 {
            0
        }
        fn set_max_bytes(&mut self, _max_bytes: i64) {}
        fn get_max_bytes_for_testing(&self) -> i64 {
            0
        }
    }

    /// The disk cache, with a backend made in the way `mode` says.
    fn new_disk_cache(mode: BackendMode, probe: Probe) -> Rc<SharedDictionaryDiskCache> {
        let create: CreateBackendFn =
            Box::new(move |_, _, callback: BackendResultCallback| match mode {
                BackendMode::SyncSuccess => BackendResult {
                    net_error: OK,
                    backend: Some(Box::new(ScriptedBackend {
                        probe: probe.clone(),
                    })),
                },
                BackendMode::SyncFailure => BackendResult::make_error(ERR_FAILED),
                BackendMode::AsyncSuccess | BackendMode::AsyncFailure => {
                    *probe.backend_callback.borrow_mut() = Some(callback);
                    BackendResult::make_error(ERR_IO_PENDING)
                }
            });
        let cache = Rc::new(SharedDictionaryDiskCache::with_create_cache_backend(create));
        cache.initialize(Path::new(""), None);
        cache
    }

    /// Finishes the creation of an asynchronous backend.
    fn finish_backend(probe: &Probe, mode: BackendMode) {
        let callback = probe
            .backend_callback
            .borrow_mut()
            .take()
            .expect("backend creation is pending");
        let result = match mode {
            BackendMode::AsyncSuccess => BackendResult {
                net_error: OK,
                backend: Some(Box::new(ScriptedBackend {
                    probe: probe.clone(),
                })),
            },
            _ => BackendResult::make_error(ERR_FAILED),
        };
        callback(result);
    }

    /// Finishes the oldest pending `CreateEntry`.
    fn finish_create_entry(probe: &Probe, result: EntryResult) {
        let callback = probe
            .create_entry_callbacks
            .borrow_mut()
            .pop_front()
            .expect("CreateEntry is pending");
        callback(result);
    }

    /// Finishes the oldest pending `WriteData` with `result`.
    fn finish_write(probe: &Probe, result: i32) {
        let callback = probe
            .write_callbacks
            .borrow_mut()
            .pop_front()
            .expect("WriteData is pending");
        callback(result);
    }

    type Outcome = Rc<RefCell<Option<(WriterResult, usize, [u8; SHA256_SIZE])>>>;

    fn outcome_callback(outcome: &Outcome) -> FinishCallback {
        let outcome = Rc::clone(outcome);
        Box::new(move |result, size, hash| {
            *outcome.borrow_mut() = Some((result, size, hash));
        })
    }

    fn new_writer(
        cache: &Rc<SharedDictionaryDiskCache>,
        outcome: &Outcome,
        histograms: &Histograms,
    ) -> (SharedDictionaryWriterOnDisk, UnguessableToken) {
        let token = UnguessableToken::create(&SystemRandom);
        let writer = SharedDictionaryWriterOnDisk::new(
            token,
            outcome_callback(outcome),
            Rc::downgrade(cache),
            &ReferencePrimitives,
            histograms.clone(),
        );
        (writer, token)
    }

    fn sha256(data: &[u8]) -> [u8; SHA256_SIZE] {
        crypto_s1::hash::sha256(&ReferencePrimitives, data)
    }

    fn sample(histograms: &Histograms, result: SharedDictionaryStorageResult) {
        assert_eq!(
            vec![result as i64],
            histograms.samples(HISTOGRAM),
            "storage result sample"
        );
    }

    /// The combinations of the sync and async steps that the C++ tests loop
    /// over: the backend, the entry and the write.
    fn sync_combinations() -> Vec<(bool, bool, bool)> {
        let mut out = Vec::new();
        for backend in [false, true] {
            for entry in [false, true] {
                for write in [false, true] {
                    out.push((backend, entry, write));
                }
            }
        }
        out
    }

    fn entry_box(probe: &Probe) -> Box<dyn Entry> {
        Box::new(ScriptedEntry {
            probe: probe.clone(),
        })
    }

    #[test]
    fn simple_write() {
        for (sync_backend, sync_entry, sync_write) in sync_combinations() {
            let probe = Probe::default();
            probe.write_mode.set(Some(if sync_write {
                WriteMode::Sync
            } else {
                WriteMode::Async
            }));
            probe.create_entry_mode.set(Some(if sync_entry {
                EntryMode::Sync
            } else {
                EntryMode::Async
            }));
            let histograms = Histograms::default();
            let outcome: Outcome = Rc::default();
            let backend_mode = if sync_backend {
                BackendMode::SyncSuccess
            } else {
                BackendMode::AsyncSuccess
            };
            let cache = new_disk_cache(backend_mode, probe.clone());
            let (mut writer, token) = new_writer(&cache, &outcome, &histograms);
            writer.initialize();
            writer.Append(TEST_DATA);
            writer.Finish();
            if !sync_backend {
                finish_backend(&probe, backend_mode);
            }
            if !sync_entry {
                finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
            }
            if !sync_write {
                finish_write(&probe, i32::try_from(TEST_DATA.len()).unwrap());
            }
            assert_eq!(
                Some((WriterResult::kSuccess, TEST_DATA.len(), sha256(TEST_DATA))),
                *outcome.borrow()
            );
            assert_eq!(
                vec![token.token().to_string().into_bytes()],
                *probe.create_entry_keys.borrow()
            );
            assert_eq!(
                vec![WriteCall {
                    index: DICTIONARY_STREAM_INDEX,
                    offset: 0,
                    data: TEST_DATA.to_vec(),
                }],
                *probe.write_calls.borrow()
            );
            drop(writer);
        }
    }

    #[test]
    fn create_backend_failure() {
        for sync_backend in [false, true] {
            let probe = Probe::default();
            let histograms = Histograms::default();
            let outcome: Outcome = Rc::default();
            let backend_mode = if sync_backend {
                BackendMode::SyncFailure
            } else {
                BackendMode::AsyncFailure
            };
            let cache = new_disk_cache(backend_mode, probe.clone());
            let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
            writer.initialize();
            writer.Append(TEST_DATA);
            writer.Finish();
            if !sync_backend {
                finish_backend(&probe, backend_mode);
            }
            assert_eq!(
                Some(WriterResult::kErrorCreateEntryFailed),
                outcome.borrow().map(|o| o.0)
            );
            sample(
                &histograms,
                SharedDictionaryStorageResult::kErrorCreateEntryFailed,
            );
            drop(writer);
        }
    }

    #[test]
    fn create_entry_failure() {
        for (sync_backend, sync_entry, sync_write) in sync_combinations() {
            // The entry is not created, so no write happens. The combinations
            // of the write are not used.
            if sync_write {
                continue;
            }
            let probe = Probe::default();
            probe.create_entry_mode.set(Some(if sync_entry {
                EntryMode::SyncFailure
            } else {
                EntryMode::Async
            }));
            let histograms = Histograms::default();
            let outcome: Outcome = Rc::default();
            let backend_mode = if sync_backend {
                BackendMode::SyncSuccess
            } else {
                BackendMode::AsyncSuccess
            };
            let cache = new_disk_cache(backend_mode, probe.clone());
            let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
            writer.initialize();
            writer.Append(TEST_DATA);
            writer.Finish();
            if !sync_backend {
                finish_backend(&probe, backend_mode);
            }
            if !sync_entry {
                finish_create_entry(&probe, EntryResult::make_error(ERR_FAILED));
            }
            assert_eq!(
                Some(WriterResult::kErrorCreateEntryFailed),
                outcome.borrow().map(|o| o.0)
            );
            assert!(probe.write_calls.borrow().is_empty());
            sample(
                &histograms,
                SharedDictionaryStorageResult::kErrorCreateEntryFailed,
            );
            drop(writer);
        }
    }

    #[test]
    fn write_data_failure() {
        for (sync_backend, sync_entry, sync_write) in sync_combinations() {
            let probe = Probe::default();
            probe.write_mode.set(Some(if sync_write {
                WriteMode::SyncFailure
            } else {
                WriteMode::Async
            }));
            let histograms = Histograms::default();
            let outcome: Outcome = Rc::default();
            let backend_mode = if sync_backend {
                BackendMode::SyncSuccess
            } else {
                BackendMode::AsyncSuccess
            };
            probe.create_entry_mode.set(Some(if sync_entry {
                EntryMode::Sync
            } else {
                EntryMode::Async
            }));
            let cache = new_disk_cache(backend_mode, probe.clone());
            let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
            writer.initialize();
            writer.Append(TEST_DATA);
            writer.Finish();
            if !sync_backend {
                finish_backend(&probe, backend_mode);
            }
            if !sync_entry {
                finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
            }
            if !sync_write {
                finish_write(&probe, ERR_FAILED);
            }
            assert_eq!(
                Some(WriterResult::kErrorWriteDataFailed),
                outcome.borrow().map(|o| o.0)
            );
            assert!(probe.doomed.get());
            sample(
                &histograms,
                SharedDictionaryStorageResult::kErrorWriteDataFailed,
            );
            drop(writer);
        }
    }

    #[test]
    fn multiple_write() {
        let probe = Probe::default();
        probe.write_mode.set(Some(WriteMode::Async));
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        writer.Append(TEST_DATA1);
        writer.Append(TEST_DATA2);
        writer.Finish();
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        assert_eq!(
            vec![
                WriteCall {
                    index: DICTIONARY_STREAM_INDEX,
                    offset: 0,
                    data: TEST_DATA1.to_vec(),
                },
                WriteCall {
                    index: DICTIONARY_STREAM_INDEX,
                    offset: 6,
                    data: TEST_DATA2.to_vec(),
                },
            ],
            *probe.write_calls.borrow()
        );
        finish_write(&probe, i32::try_from(TEST_DATA1.len()).unwrap());
        assert!(outcome.borrow().is_none());
        finish_write(&probe, i32::try_from(TEST_DATA2.len()).unwrap());
        let expected: Vec<u8> = [TEST_DATA1, TEST_DATA2].concat();
        assert_eq!(
            Some((WriterResult::kSuccess, expected.len(), sha256(&expected))),
            *outcome.borrow()
        );
        drop(writer);
    }

    #[test]
    fn multiple_write_sync_write() {
        let probe = Probe::default();
        probe.write_mode.set(Some(WriteMode::Sync));
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        writer.Append(TEST_DATA1);
        writer.Append(TEST_DATA2);
        writer.Finish();
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        let expected: Vec<u8> = [TEST_DATA1, TEST_DATA2].concat();
        assert_eq!(
            Some((WriterResult::kSuccess, expected.len(), sha256(&expected))),
            *outcome.borrow()
        );
        drop(writer);
    }

    #[test]
    fn async_write_failure_on_multiple_writes() {
        let probe = Probe::default();
        probe.write_mode.set(Some(WriteMode::Async));
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        writer.Append(TEST_DATA1);
        writer.Append(TEST_DATA2);
        writer.Finish();
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        finish_write(&probe, ERR_FAILED);
        assert_eq!(
            Some(WriterResult::kErrorWriteDataFailed),
            outcome.borrow().map(|o| o.0)
        );
        assert!(probe.doomed.get());
        // The second write completes after the failure. It must not finish the
        // writer again.
        finish_write(&probe, ERR_FAILED);
        assert_eq!(
            Some(WriterResult::kErrorWriteDataFailed),
            outcome.borrow().map(|o| o.0)
        );
        sample(
            &histograms,
            SharedDictionaryStorageResult::kErrorWriteDataFailed,
        );
        drop(writer);
    }

    #[test]
    fn sync_write_failure_on_multiple_writes() {
        let probe = Probe::default();
        probe.write_mode.set(Some(WriteMode::SyncFailure));
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        writer.Append(TEST_DATA1);
        writer.Append(TEST_DATA2);
        writer.Finish();
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        assert_eq!(
            Some(WriterResult::kErrorWriteDataFailed),
            outcome.borrow().map(|o| o.0)
        );
        // Only the first write was attempted.
        assert_eq!(1, probe.write_calls.borrow().len());
        assert!(probe.doomed.get());
        sample(
            &histograms,
            SharedDictionaryStorageResult::kErrorWriteDataFailed,
        );
        drop(writer);
    }

    #[test]
    fn aborted_without_write() {
        let probe = Probe::default();
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        drop(writer);
        assert!(probe.doomed.get());
        assert_eq!(
            Some(WriterResult::kErrorAborted),
            outcome.borrow().map(|o| o.0)
        );
        sample(&histograms, SharedDictionaryStorageResult::kErrorAborted);
    }

    #[test]
    fn aborted_after_write() {
        let probe = Probe::default();
        probe.write_mode.set(Some(WriteMode::Async));
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        writer.Append(TEST_DATA);
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        finish_write(&probe, i32::try_from(TEST_DATA.len()).unwrap());
        drop(writer);
        assert!(probe.doomed.get());
        assert_eq!(
            Some(WriterResult::kErrorAborted),
            outcome.borrow().map(|o| o.0)
        );
        sample(&histograms, SharedDictionaryStorageResult::kErrorAborted);
    }

    #[test]
    fn aborted_while_write_pending() {
        // The pending write keeps the writer alive, as the C++ callback does.
        // The writer is aborted when the write completes.
        let probe = Probe::default();
        probe.write_mode.set(Some(WriteMode::Async));
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        writer.Append(TEST_DATA);
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        drop(writer);
        assert!(!probe.doomed.get());
        assert_eq!(None, outcome.borrow().map(|o| o.0));
        finish_write(&probe, i32::try_from(TEST_DATA.len()).unwrap());
        assert!(probe.doomed.get());
        assert_eq!(
            Some(WriterResult::kErrorAborted),
            outcome.borrow().map(|o| o.0)
        );
        sample(&histograms, SharedDictionaryStorageResult::kErrorAborted);
    }

    #[test]
    fn aborted_while_create_entry_pending() {
        // The pending CreateEntry callback keeps the writer alive. The writer
        // is aborted when the callback has run.
        let probe = Probe::default();
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        drop(writer);
        assert_eq!(None, outcome.borrow().map(|o| o.0));
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        assert!(probe.doomed.get());
        assert_eq!(
            Some(WriterResult::kErrorAborted),
            outcome.borrow().map(|o| o.0)
        );
        sample(&histograms, SharedDictionaryStorageResult::kErrorAborted);
    }

    #[test]
    fn error_size_zero() {
        let probe = Probe::default();
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        writer.Finish();
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        assert_eq!(
            Some(WriterResult::kErrorSizeZero),
            outcome.borrow().map(|o| o.0)
        );
        assert!(probe.doomed.get());
        drop(writer);
        sample(&histograms, SharedDictionaryStorageResult::kErrorSizeZero);
    }

    #[test]
    fn error_size_exceeds_limit_before_on_entry() {
        let _limit = set_dictionary_size_limit_for_testing(TEST_DATA1.len());
        let probe = Probe::default();
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        writer.Append(TEST_DATA1);
        assert_eq!(None, outcome.borrow().map(|o| o.0));
        writer.Append(b"x");
        assert_eq!(
            Some(WriterResult::kErrorSizeExceedsLimit),
            outcome.borrow().map(|o| o.0)
        );
        writer.Append(TEST_DATA2);
        writer.Finish();
        finish_backend(&probe, BackendMode::AsyncSuccess);
        // The entry that is created after the failure is not used.
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        assert!(probe.write_calls.borrow().is_empty());
        sample(
            &histograms,
            SharedDictionaryStorageResult::kErrorSizeExceedsLimit,
        );
        drop(writer);
    }

    #[test]
    fn error_size_exceeds_limit_after_on_entry() {
        let _limit = set_dictionary_size_limit_for_testing(TEST_DATA1.len());
        let probe = Probe::default();
        probe.write_mode.set(Some(WriteMode::Async));
        probe.create_entry_mode.set(Some(EntryMode::Async));
        let histograms = Histograms::default();
        let outcome: Outcome = Rc::default();
        let cache = new_disk_cache(BackendMode::AsyncSuccess, probe.clone());
        let (mut writer, _) = new_writer(&cache, &outcome, &histograms);
        writer.initialize();
        finish_backend(&probe, BackendMode::AsyncSuccess);
        finish_create_entry(&probe, EntryResult::make_created(entry_box(&probe)));
        writer.Append(TEST_DATA1);
        finish_write(&probe, i32::try_from(TEST_DATA1.len()).unwrap());
        assert_eq!(None, outcome.borrow().map(|o| o.0));
        assert!(!probe.doomed.get());
        writer.Append(b"x");
        assert_eq!(
            Some(WriterResult::kErrorSizeExceedsLimit),
            outcome.borrow().map(|o| o.0)
        );
        assert!(probe.doomed.get());
        writer.Append(TEST_DATA2);
        writer.Finish();
        sample(
            &histograms,
            SharedDictionaryStorageResult::kErrorSizeExceedsLimit,
        );
        drop(writer);
    }
}
