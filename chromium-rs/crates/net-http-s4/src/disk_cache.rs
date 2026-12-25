// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/disk_cache.{h,cc}`.
//!
//! The header declares the cache interfaces (`Backend`, `Entry`, the file
//! operations) and the result types. The `.cc` file has `CacheCreator`, which
//! creates a backend and retries after a failure, and `TrivialFileOperations`.
//!
//! The backends (blockfile, simple, SQL and memory) are not ported. They are
//! given to `CacheCreator` through `BackendCreator`. The file system and the
//! task runner are also given by the caller, through `DiskCacheEnv`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_IO_PENDING, ERR_NOT_IMPLEMENTED, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::cache_type::{BackendType, CacheType};
use net_base_s4::io_buffer::IOBuffer;
use net_log_s1::net_log::NetLog;

use crate::backend_cleanup_tracker::BackendCleanupTracker;
use crate::cache_encryption_delegate::CacheEncryptionDelegate;
use crate::cache_file::CacheFile;
use crate::external::{OnceClosure, SequencedTaskRunner};
use crate::trivial_cache_entry_hasher::CacheEntryHasher;

/// `base::File::Error`, as the number that the file system returns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileError(pub i32);

/// `base::File::Info`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileInfo {
    pub size: i64,
    pub is_directory: bool,
    pub is_symbolic_link: bool,
    pub last_modified: Time,
    pub last_accessed: Time,
    pub creation_time: Time,
}

/// `disk_cache::ResetHandling`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetHandling {
    /// Reset the cache before it is opened.
    Reset,
    /// Reset the cache only if opening it fails.
    ResetOnError,
    /// Never reset the cache.
    NeverReset,
}

/// `kMaxWebUICodeCacheSize`.
pub const MAX_WEB_UI_CODE_CACHE_SIZE: i32 = 5 * 1024 * 1024;

/// `disk_cache::BackendResult`: a backend, or the error that stopped it.
pub struct BackendResult {
    pub net_error: Error,
    pub backend: Option<Box<dyn Backend>>,
}

impl Default for BackendResult {
    /// `BackendResult::BackendResult`: an error, with no backend.
    fn default() -> Self {
        Self {
            net_error: ERR_FAILED,
            backend: None,
        }
    }
}

impl BackendResult {
    /// `BackendResult::MakeError`. `error_in` should not be `OK`.
    pub fn make_error(error_in: Error) -> BackendResult {
        BackendResult {
            net_error: error_in,
            backend: None,
        }
    }

    /// `BackendResult::Make`.
    pub fn make(backend_in: Box<dyn Backend>) -> BackendResult {
        BackendResult {
            net_error: OK,
            backend: Some(backend_in),
        }
    }
}

/// `BackendResultCallback`.
pub type BackendResultCallback = Box<dyn FnOnce(BackendResult)>;

/// `EntryResultCallback`.
pub type EntryResultCallback = Box<dyn FnOnce(EntryResult)>;

/// `RangeResultCallback`.
pub type RangeResultCallback = Box<dyn FnOnce(RangeResult)>;

/// `GetEntryCountCallback`.
pub type GetEntryCountCallback = Box<dyn FnOnce(i32)>;

/// `disk_cache::EntryDeleter`: closes an entry when it is released.
#[derive(Debug, Default)]
pub struct EntryDeleter;

impl EntryDeleter {
    /// `operator()(Entry*)`.
    pub fn call(&self, entry: &mut dyn Entry) {
        entry.close();
    }
}

/// `disk_cache::EntryResult`: an opened or created entry, or an error. The
/// entry is closed when the result is dropped, as `ScopedEntryPtr` does in
/// C++.
pub struct EntryResult {
    net_error: Error,
    opened: bool,
    entry: Option<Box<dyn Entry>>,
}

impl Default for EntryResult {
    /// `EntryResult::EntryResult`.
    fn default() -> Self {
        Self {
            net_error: ERR_FAILED,
            opened: false,
            entry: None,
        }
    }
}

impl Drop for EntryResult {
    /// `~EntryResult`: the entry is closed by `EntryDeleter`.
    fn drop(&mut self) {
        if let Some(mut entry) = self.entry.take() {
            EntryDeleter.call(entry.as_mut());
        }
    }
}

impl EntryResult {
    /// `EntryResult::MakeOpened`.
    pub fn make_opened(new_entry: Box<dyn Entry>) -> EntryResult {
        EntryResult {
            net_error: OK,
            opened: true,
            entry: Some(new_entry),
        }
    }

    /// `EntryResult::MakeCreated`.
    pub fn make_created(new_entry: Box<dyn Entry>) -> EntryResult {
        EntryResult {
            net_error: OK,
            opened: false,
            entry: Some(new_entry),
        }
    }

    /// `EntryResult::MakeError`. `status` should not be `OK`.
    pub fn make_error(status: Error) -> EntryResult {
        EntryResult {
            net_error: status,
            opened: false,
            entry: None,
        }
    }

    /// `ReleaseEntry`: gives the entry to the caller, without closing it.
    pub fn release_entry(&mut self) -> Option<Box<dyn Entry>> {
        let entry = self.entry.take();
        self.net_error = ERR_FAILED;
        self.opened = false;
        entry
    }

    /// `net_error()`.
    pub fn net_error(&self) -> Error {
        self.net_error
    }

    /// `opened()`.
    pub fn opened(&self) -> bool {
        self.opened
    }
}

/// `disk_cache::RangeResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangeResult {
    pub net_error: Error,
    pub start: i64,
    pub available_len: i32,
}

impl Default for RangeResult {
    /// `RangeResult() = default`: an error, with no range.
    fn default() -> Self {
        Self {
            net_error: ERR_FAILED,
            start: -1,
            available_len: 0,
        }
    }
}

impl RangeResult {
    /// `RangeResult(Error)`.
    pub fn from_error(error: Error) -> Self {
        Self {
            net_error: error,
            ..Self::default()
        }
    }

    /// `RangeResult(int64_t start, int available_len)`.
    pub fn from_range(start: i64, available_len: i32) -> Self {
        Self {
            net_error: OK,
            start,
            available_len,
        }
    }
}

/// `BackendFileOperations::FileEnumerationEntry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileEnumerationEntry {
    pub path: PathBuf,
    pub size: i64,
    pub last_accessed: Time,
    pub last_modified: Time,
}

impl FileEnumerationEntry {
    /// `FileEnumerationEntry(path, size, last_accessed, last_modified)`.
    pub fn new(path: PathBuf, size: i64, last_accessed: Time, last_modified: Time) -> Self {
        Self {
            path,
            size,
            last_accessed,
            last_modified,
        }
    }
}

/// `BackendFileOperations::DeleteFileMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeleteFileMode {
    #[default]
    Default,
    EnsureImmediateAvailability,
}

/// `BackendFileOperations::FileEnumerator`.
pub trait FileEnumerator {
    /// `Next`: the next file, or `None` at the end.
    fn next(&mut self) -> Option<FileEnumerationEntry>;

    /// `HasError`.
    fn has_error(&self) -> bool;
}

/// The enumerator of the file system (`base::SimpleFileEnumerator`).
pub trait SimpleFileEnumerator {
    /// `Next`.
    fn next(&mut self) -> Option<FileEnumerationEntry>;

    /// `HasError`.
    fn has_error(&self) -> bool;
}

/// The file operations of a backend: `disk_cache::BackendFileOperations`.
pub trait BackendFileOperations {
    /// `CreateDirectory`.
    fn create_directory(&mut self, path: &Path) -> bool;

    /// `PathExists`.
    fn path_exists(&mut self, path: &Path) -> bool;

    /// `DirectoryExists`.
    fn directory_exists(&mut self, path: &Path) -> bool;

    /// `OpenFile`. `flags` are the `base::File` open flags.
    fn open_file(&mut self, path: &Path, flags: u32) -> Box<dyn CacheFile>;

    /// `DeleteFile`.
    fn delete_file(&mut self, path: &Path, mode: DeleteFileMode) -> bool;

    /// `ReplaceFile`.
    fn replace_file(&mut self, from_path: &Path, to_path: &Path, error: &mut FileError) -> bool;

    /// `GetFileInfo`. `None` if the information cannot be read.
    fn get_file_info(&mut self, path: &Path) -> Option<FileInfo>;

    /// `EnumerateFiles`.
    fn enumerate_files(&mut self, path: &Path) -> Box<dyn FileEnumerator>;

    /// `CleanupDirectory`. `callback` runs later, after this call returns.
    fn cleanup_directory(&mut self, path: &Path, callback: Box<dyn FnOnce(bool)>);

    /// `Unbind`.
    fn unbind(&mut self) -> Box<dyn UnboundBackendFileOperations>;

    /// `IsEncrypted`.
    fn is_encrypted(&self) -> bool;
}

/// `disk_cache::UnboundBackendFileOperations`.
pub trait UnboundBackendFileOperations {
    /// `Bind`: the operations on the sequence of `task_runner`.
    fn bind(&mut self, task_runner: Rc<dyn SequencedTaskRunner>) -> Box<dyn BackendFileOperations>;
}

/// `disk_cache::BackendFileOperationsFactory` (a `RefCounted` interface).
pub trait BackendFileOperationsFactory {
    /// `Create`.
    fn create(&self, task_runner: Rc<dyn SequencedTaskRunner>) -> Box<dyn BackendFileOperations>;

    /// `CreateUnbound`.
    fn create_unbound(&self) -> Box<dyn UnboundBackendFileOperations>;
}

/// `disk_cache::Backend::Iterator`.
pub trait BackendIterator {
    /// `OpenNextEntry`.
    fn open_next_entry(&mut self, callback: EntryResultCallback) -> EntryResult;
}

/// `disk_cache::Backend`: a cache.
pub trait Backend {
    /// `GetCacheType`. The C++ base class stores the type, so each backend
    /// keeps it.
    fn get_cache_type(&self) -> CacheType;

    /// `GetEntryCount`. Returns the count, or the error.
    fn get_entry_count(&self, callback: GetEntryCountCallback) -> Result<i32, Error>;

    /// `OpenOrCreateEntry`.
    fn open_or_create_entry(
        &mut self,
        key: &[u8],
        priority: net_base_s2::request_priority::RequestPriority,
        callback: EntryResultCallback,
    ) -> EntryResult;

    /// `OpenEntry`.
    fn open_entry(
        &mut self,
        key: &[u8],
        priority: net_base_s2::request_priority::RequestPriority,
        callback: EntryResultCallback,
    ) -> EntryResult;

    /// `CreateEntry`.
    fn create_entry(
        &mut self,
        key: &[u8],
        priority: net_base_s2::request_priority::RequestPriority,
        callback: EntryResultCallback,
    ) -> EntryResult;

    /// `DoomEntry`.
    fn doom_entry(
        &mut self,
        key: &[u8],
        priority: net_base_s2::request_priority::RequestPriority,
        callback: CompletionOnceCallback,
    ) -> Error;

    /// `DoomAllEntries`.
    fn doom_all_entries(&mut self, callback: CompletionOnceCallback) -> Error;

    /// `DoomEntriesBetween`.
    fn doom_entries_between(
        &mut self,
        initial_time: Time,
        end_time: Time,
        callback: CompletionOnceCallback,
    ) -> Error;

    /// `DoomEntriesSince`.
    fn doom_entries_since(&mut self, initial_time: Time, callback: CompletionOnceCallback)
        -> Error;

    /// `CalculateSizeOfAllEntries`.
    fn calculate_size_of_all_entries(&mut self, callback: Box<dyn FnOnce(i64)>) -> i64;

    /// `CalculateSizeOfEntriesBetween`. Not implemented by default, as in C++.
    fn calculate_size_of_entries_between(
        &mut self,
        _initial_time: Time,
        _end_time: Time,
        _callback: Box<dyn FnOnce(i64)>,
    ) -> i64 {
        ERR_NOT_IMPLEMENTED as i64
    }

    /// `CreateIterator`.
    fn create_iterator(&mut self) -> Box<dyn BackendIterator>;

    /// `GetStats`. Appends the statistics as name and value pairs.
    fn get_stats(&mut self, stats: &mut Vec<(Vec<u8>, Vec<u8>)>);

    /// `OnExternalCacheHit`.
    fn on_external_cache_hit(&mut self, key: &[u8]);

    /// `GetEntryInMemoryData`. Returns 0 by default, as in C++.
    fn get_entry_in_memory_data(&mut self, _key: &[u8]) -> u8 {
        0
    }

    /// `MaxFileSize`.
    fn max_file_size(&self) -> i64;

    /// `OnBrowserIdle`. Does nothing by default.
    fn on_browser_idle(&mut self) {}

    /// `SetMaxBytes`, in bytes (`base::ByteSize` in C++).
    fn set_max_bytes(&mut self, max_bytes: i64);

    /// `GetMaxBytesForTesting`, in bytes (`base::ByteSize` in C++).
    fn get_max_bytes_for_testing(&self) -> i64;
}

/// `disk_cache::MemBackendImpl`: a memory backend, which can be given a
/// callback that runs after its cleanup.
pub trait MemBackend: Backend {
    /// `SetPostCleanupCallback`.
    fn set_post_cleanup_callback(&mut self, callback: OnceClosure);
}

/// `disk_cache::Entry`: one entry of a cache. C++ entries delete themselves
/// in `Close`, so `close` ends the entry's life. The box is dropped after it.
pub trait Entry {
    /// `Doom`.
    fn doom(&mut self);

    /// `Close`.
    fn close(&mut self);

    /// `GetKey`.
    fn get_key(&self) -> Vec<u8>;

    /// `GetLastUsed`.
    fn get_last_used(&self) -> Time;

    /// `GetDataSize`.
    fn get_data_size(&self, index: i32) -> i64;

    /// `ReadData`. The buffer is shared with the caller until `callback` runs.
    fn read_data(
        &mut self,
        index: i32,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `WriteData`.
    fn write_data(
        &mut self,
        index: i32,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        truncate: bool,
    ) -> i32;

    /// `ReadSparseData`.
    fn read_sparse_data(
        &mut self,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `WriteSparseData`.
    fn write_sparse_data(
        &mut self,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `GetAvailableRange`.
    fn get_available_range(
        &mut self,
        offset: i64,
        len: i32,
        callback: RangeResultCallback,
    ) -> RangeResult;

    /// `CouldBeSparse`.
    fn could_be_sparse(&self) -> bool;

    /// `CancelSparseIO`.
    fn cancel_sparse_io(&mut self);

    /// `ReadyForSparseIO`.
    fn ready_for_sparse_io(&mut self, callback: CompletionOnceCallback) -> Error;

    /// `SetEntryInMemoryData`. Does nothing by default.
    fn set_entry_in_memory_data(&mut self, _data: u8) {}

    /// `SetLastUsedTimeForTest`.
    fn set_last_used_time_for_test(&mut self, time: Time);
}

/// `ApplicationStatusListenerGetter` is Android only, and is not ported.
/// `ScopedEntryPtr` is `EntryResult`, which closes its entry when dropped.
/// The SQL backend and its shared cache methods are not ported. They are behind
/// `ENABLE_DISK_CACHE_SQL_BACKEND`, and `BackendType` has no value for it.
///
/// `base::SplitOnceCallback`: two callbacks, of which only the first one that
/// is run calls `callback`.
pub fn split_once_callback(callback: OnceClosure) -> (OnceClosure, OnceClosure) {
    let shared = Rc::new(RefCell::new(Some(callback)));
    let first = shared.clone();
    let second = shared;
    (
        Box::new(move || {
            let cb = first.borrow_mut().take();
            if let Some(cb) = cb {
                cb();
            }
        }),
        Box::new(move || {
            let cb = second.borrow_mut().take();
            if let Some(cb) = cb {
                cb();
            }
        }),
    )
}

/// `base::BarrierClosure(num_closures, callback)`: runs `callback` after the
/// returned closure has been called `num_closures` times.
pub fn barrier_closure(num_closures: usize, callback: OnceClosure) -> Rc<dyn Fn()> {
    let state = Rc::new(RefCell::new((num_closures, Some(callback))));
    Rc::new(move || {
        // The state is not borrowed while the callback runs, since it may call
        // the closure again.
        let ready = {
            let mut state = state.borrow_mut();
            state.0 = state.0.saturating_sub(1);
            if state.0 == 0 {
                state.1.take()
            } else {
                None
            }
        };
        if let Some(callback) = ready {
            callback();
        }
    })
}

/// The file system: the `base::` file functions, and the helpers of
/// `disk_cache` that are not ported. The implementation is supplied by the
/// caller. The file functions of C++ are blocking calls, and the caller runs
/// them on the right sequence.
pub trait FileSystem {
    /// `base::CreateDirectory`.
    fn create_directory(&self, path: &Path) -> bool;

    /// `base::PathExists`.
    fn path_exists(&self, path: &Path) -> bool;

    /// `base::DirectoryExists`.
    fn directory_exists(&self, path: &Path) -> bool;

    /// `base::File(path, flags)`, wrapped as `BasicCacheFile`.
    fn open_file(&self, path: &Path, flags: u32) -> Box<dyn CacheFile>;

    /// `base::DeleteFile`.
    fn delete_file(&self, path: &Path) -> bool;

    /// `simple_util::SimpleCacheDeleteFile`.
    fn simple_cache_delete_file(&self, path: &Path) -> bool;

    /// `base::ReplaceFile`.
    fn replace_file(&self, from_path: &Path, to_path: &Path, error: &mut FileError) -> bool;

    /// `base::GetFileInfo`.
    fn get_file_info(&self, path: &Path) -> Option<FileInfo>;

    /// `base::SimpleFileEnumerator`, over `path`.
    fn enumerate_files(&self, path: &Path) -> Box<dyn SimpleFileEnumerator>;

    /// `disk_cache::CleanupDirectory`. `callback` runs later, with whether the
    /// cleanup succeeded.
    fn cleanup_directory(&self, path: &Path, callback: Box<dyn FnOnce(bool)>);
}

/// A backend that is created, and then initialized asynchronously. The
/// `Init` callback runs later, after `init` returns.
pub trait InitBackend: Backend {
    /// `Init`. `callback` gets the result, as an error code.
    fn init(&mut self, callback: Box<dyn FnOnce(i32)>);

    /// `SetMaxSize`. Only the blockfile backend has it. Other backends return
    /// true, which is what C++ does without it.
    fn set_max_size(&mut self, _max_bytes: i64) -> bool {
        true
    }
}

/// Makes the backends that `CacheCreator` uses. The backends are not ported.
pub trait BackendCreator {
    /// `MemBackendImpl::CreateBackend`. `None` if the cache cannot be made.
    fn create_mem_backend(
        &self,
        max_bytes: i64,
        net_log: Option<&NetLog>,
    ) -> Option<Box<dyn MemBackend>>;

    /// `new SimpleBackendImpl(...)`. The backend is not initialized yet.
    #[allow(clippy::too_many_arguments)]
    fn create_simple_backend(
        &self,
        file_operations_factory: Option<Rc<dyn BackendFileOperationsFactory>>,
        path: &Path,
        cleanup_tracker: Option<Rc<BackendCleanupTracker>>,
        max_bytes: i64,
        cache_type: CacheType,
        cache_entry_hasher: Box<dyn CacheEntryHasher>,
        net_log: Option<&NetLog>,
    ) -> Box<dyn InitBackend>;

    /// `new BackendImpl(...)`, the blockfile backend. The backend is not
    /// initialized yet.
    fn create_blockfile_backend(
        &self,
        path: &Path,
        cleanup_tracker: Option<Rc<BackendCleanupTracker>>,
        cache_type: CacheType,
        net_log: Option<&NetLog>,
    ) -> Box<dyn InitBackend>;
}

/// What the cache code needs from the process: the task runner of the
/// current sequence, the clock, the histograms, the file system, the backend
/// creator and the feature flags.
pub trait DiskCacheEnv {
    /// `SequencedTaskRunner::GetCurrentDefault()`.
    fn current_task_runner(&self) -> Rc<dyn SequencedTaskRunner>;

    /// `TimeTicks::Now()`, as the time since the origin of the clock.
    fn ticks_now(&self) -> TimeDelta;

    /// Records a time in the histogram `name`, as `UmaHistogramTimes` does.
    fn record_histogram_time(&self, name: &str, time: TimeDelta);

    /// The file system.
    fn file_system(&self) -> Rc<dyn FileSystem>;

    /// The backends.
    fn backend_creator(&self) -> Rc<dyn BackendCreator>;

    /// `TrivialCacheEntryHasher()`.
    fn trivial_cache_entry_hasher(&self) -> Box<dyn CacheEntryHasher>;

    /// `base::FeatureList::IsEnabled(net::features::kEnableBackendCleanupTrackerOnHttpCache)`.
    fn is_backend_cleanup_tracker_on_http_cache_enabled(&self) -> bool;

    /// `base::ThreadPoolInstance::Get()->FlushForTesting()`.
    fn flush_thread_pool_for_testing(&self);

    /// `base::ThreadPoolInstance::Get()->FlushAsyncForTesting(callback)`.
    fn flush_thread_pool_async(&self, callback: OnceClosure);

    /// `BackendImpl::FlushForTesting()`.
    fn flush_backends_for_testing(&self);

    /// `BackendImpl::FlushAsynchronouslyForTesting(callback)`.
    fn flush_backends_async(&self, callback: OnceClosure);
}

/// `RecordDiskCacheInitTime`.
fn record_disk_cache_init_time(env: &dyn DiskCacheEnv, time: TimeDelta) {
    env.record_histogram_time("HttpCache.TimeToInitDiskCache", time);
}

/// `disk_cache::CacheCreator` (in `disk_cache.cc`). It creates a cache,
/// and retries after a failure. The callbacks that it gives to the backends
/// run after the call that gave them returns.
///
/// The creator is shared with the callbacks that are waiting for it, so the
/// methods take the `Rc`. C++ deletes the creator in `DoCallback`. Here it is
/// freed when the last callback is dropped.
pub struct CacheCreator {
    env: Rc<dyn DiskCacheEnv>,
    path: PathBuf,
    reset_handling: ResetHandling,
    retry: bool,
    max_bytes: i64,
    cache_type: CacheType,
    backend_type: BackendType,
    file_operations_factory: Option<Rc<dyn BackendFileOperationsFactory>>,
    file_operations: Option<Box<dyn BackendFileOperations>>,
    /// `ApplicationStatusListenerGetter` is Android only, so it is not kept.
    post_cleanup_callback: Option<OnceClosure>,
    callback: Option<BackendResultCallback>,
    created_cache: Option<Box<dyn InitBackend>>,
    net_log: Option<Rc<NetLog>>,
    cleanup_tracker: Option<Rc<BackendCleanupTracker>>,
    cache_encryption_delegate: Option<Rc<RefCell<dyn CacheEncryptionDelegate>>>,
    init_start_time: TimeDelta,
}

/// `CacheCreator::SimpleBackendIsDefault`: `kSimpleBackendIsDefault`, which
/// is false on Linux, Windows and the other platforms that are not Android
/// or Fuchsia.
const SIMPLE_BACKEND_IS_DEFAULT: bool = false;

impl CacheCreator {
    /// `CacheCreator::CacheCreator`. Returns the shared creator.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        env: Rc<dyn DiskCacheEnv>,
        path: PathBuf,
        reset_handling: ResetHandling,
        max_bytes: i64,
        cache_type: CacheType,
        backend_type: BackendType,
        file_operations_factory: Option<Rc<dyn BackendFileOperationsFactory>>,
        net_log: Option<Rc<NetLog>>,
        cache_encryption_delegate: Option<Rc<RefCell<dyn CacheEncryptionDelegate>>>,
        post_cleanup_callback: Option<OnceClosure>,
        callback: BackendResultCallback,
    ) -> Rc<RefCell<CacheCreator>> {
        let init_start_time = env.ticks_now();
        Rc::new(RefCell::new(CacheCreator {
            env,
            path,
            reset_handling,
            retry: false,
            max_bytes,
            cache_type,
            backend_type,
            file_operations_factory,
            file_operations: None,
            post_cleanup_callback,
            callback: Some(callback),
            created_cache: None,
            net_log,
            cleanup_tracker: None,
            cache_encryption_delegate,
            init_start_time,
        }))
    }

    /// `CacheCreator::TryCreateCleanupTrackerAndRun`. If another cleanup has
    /// the directory, this waits for it and tries again.
    pub fn try_create_cleanup_tracker_and_run(this: &Rc<RefCell<CacheCreator>>) {
        let (env, path) = {
            let s = this.borrow();
            (s.env.clone(), s.path.clone())
        };
        let runner = env.current_task_runner();
        let retry_this = this.clone();
        let tracker = BackendCleanupTracker::try_create(
            &path,
            runner.clone(),
            Box::new(move || CacheCreator::try_create_cleanup_tracker_and_run(&retry_this)),
        );
        let post_cleanup = {
            let mut s = this.borrow_mut();
            s.cleanup_tracker = tracker.clone();
            if tracker.is_none() {
                return;
            }
            s.post_cleanup_callback.take()
        };
        if let (Some(tracker), Some(cb)) = (tracker, post_cleanup) {
            tracker.add_post_cleanup_callback(runner, cb);
        }
        let disk_cache = this.borrow().cache_type == CacheType::DiskCache;
        if disk_cache {
            CacheCreator::init_encryption_and_run(this);
        } else {
            CacheCreator::run(this);
        }
    }

    /// `CacheCreator::FailAttempt`: queues a failure, as an asynchronous task.
    pub fn fail_attempt(this: &Rc<RefCell<CacheCreator>>) {
        let (runner, handle) = {
            let s = this.borrow();
            (s.env.current_task_runner(), this.clone())
        };
        runner.post_task(Box::new(move || {
            CacheCreator::on_io_complete(&handle, ERR_FAILED);
        }));
    }

    /// `CacheCreator::InitEncryptionAndRun`.
    pub fn init_encryption_and_run(this: &Rc<RefCell<CacheCreator>>) {
        let delegate = this.borrow().cache_encryption_delegate.clone();
        if let Some(delegate) = delegate {
            let handle = this.clone();
            delegate.borrow_mut().init(Box::new(move |result| {
                CacheCreator::on_encryption_init_complete(&handle, result);
            }));
            return;
        }
        CacheCreator::run(this);
    }

    /// `CacheCreator::Run`: creates the backend for the backend type and
    /// starts its initialization.
    fn run(this: &Rc<RefCell<CacheCreator>>) {
        let (retry, reset_handling, backend_type) = {
            let s = this.borrow();
            (s.retry, s.reset_handling, s.backend_type)
        };
        if !retry && reset_handling == ResetHandling::Reset {
            // Pretend that the cache could not be created, so that `kReset`
            // and `kResetOnError` are handled by `on_io_complete`.
            CacheCreator::fail_attempt(this);
            return;
        }
        let creator = this.borrow().env.backend_creator();

        if backend_type == BackendType::CacheBackendSimple
            || (backend_type == BackendType::CacheBackendDefault && SIMPLE_BACKEND_IS_DEFAULT)
        {
            let (delegate, env) = {
                let s = this.borrow();
                (s.cache_encryption_delegate.clone(), s.env.clone())
            };
            let cache_entry_hasher = match delegate {
                Some(delegate) => {
                    let hasher = delegate.borrow_mut().get_cache_entry_hasher();
                    match hasher {
                        Some(hasher) => hasher,
                        None => {
                            CacheCreator::fail_attempt(this);
                            return;
                        }
                    }
                }
                None => env.trivial_cache_entry_hasher(),
            };
            let (factory, path, tracker, max_bytes, cache_type, net_log) = {
                let s = this.borrow();
                (
                    s.file_operations_factory.clone(),
                    s.path.clone(),
                    s.cleanup_tracker.clone(),
                    s.max_bytes,
                    s.cache_type,
                    s.net_log.clone(),
                )
            };
            let cache = creator.create_simple_backend(
                factory,
                &path,
                tracker,
                max_bytes,
                cache_type,
                cache_entry_hasher,
                net_log.as_deref(),
            );
            CacheCreator::store_and_init(this, cache);
            return;
        }

        // The blockfile backend, for the default and the blockfile types.
        let (path, tracker, cache_type, net_log, max_bytes) = {
            let s = this.borrow();
            (
                s.path.clone(),
                s.cleanup_tracker.clone(),
                s.cache_type,
                s.net_log.clone(),
                s.max_bytes,
            )
        };
        let cache =
            creator.create_blockfile_backend(&path, tracker, cache_type, net_log.as_deref());
        this.borrow_mut().created_cache = Some(cache);
        let max_size_ok = match this.borrow_mut().created_cache.as_mut() {
            Some(cache) => cache.set_max_size(max_bytes),
            None => false,
        };
        if !max_size_ok {
            CacheCreator::fail_attempt(this);
            return;
        }
        CacheCreator::init_created_cache(this);
    }

    /// Keeps `cache` as the created cache, and starts its `Init`.
    fn store_and_init(this: &Rc<RefCell<CacheCreator>>, cache: Box<dyn InitBackend>) {
        this.borrow_mut().created_cache = Some(cache);
        CacheCreator::init_created_cache(this);
    }

    /// Calls `Init` on the created cache. Its callback is `on_io_complete`.
    fn init_created_cache(this: &Rc<RefCell<CacheCreator>>) {
        let handle = this.clone();
        let mut s = this.borrow_mut();
        if let Some(cache) = s.created_cache.as_mut() {
            cache.init(Box::new(move |result| {
                CacheCreator::on_io_complete(&handle, result);
            }));
        }
    }

    /// `CacheCreator::DoCallback`: gives the result to the callback.
    fn do_callback(this: &Rc<RefCell<CacheCreator>>, net_error: i32) {
        let (callback, result) = {
            let mut s = this.borrow_mut();
            let callback = s.callback.take();
            let result = if net_error == OK {
                let cache_type = s.created_cache.as_ref().map(|cache| cache.get_cache_type());
                if cache_type == Some(CacheType::DiskCache) {
                    let elapsed = s.env.ticks_now() - s.init_start_time;
                    record_disk_cache_init_time(s.env.as_ref(), elapsed);
                }
                match s.created_cache.take() {
                    Some(cache) => BackendResult::make(cache),
                    None => BackendResult::make_error(ERR_FAILED),
                }
            } else {
                // "Unable to create cache" is logged in C++.
                s.created_cache = None;
                BackendResult::make_error(net_error)
            };
            (callback, result)
        };
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// `CacheCreator::OnEncryptionInitComplete`.
    fn on_encryption_init_complete(this: &Rc<RefCell<CacheCreator>>, result: i32) {
        if result != OK {
            CacheCreator::do_callback(this, result);
            return;
        }
        let (delegate, factory) = {
            let s = this.borrow();
            (
                s.cache_encryption_delegate.clone(),
                s.file_operations_factory.clone(),
            )
        };
        let encrypted = match delegate {
            Some(delegate) => delegate
                .borrow_mut()
                .get_encryption_file_operations_factory(factory),
            None => None,
        };
        match encrypted {
            Some(encrypted) => {
                this.borrow_mut().file_operations_factory = Some(encrypted);
                CacheCreator::run(this);
            }
            None => CacheCreator::do_callback(this, ERR_FAILED),
        }
    }

    /// `CacheCreator::OnIOComplete`: the backend has been initialized, or has
    /// failed. On a failure, the directory is cleaned and the creation is
    /// tried once more, if the reset handling allows it.
    fn on_io_complete(this: &Rc<RefCell<CacheCreator>>, result: i32) {
        let finished = {
            let s = this.borrow();
            result == OK || s.reset_handling == ResetHandling::NeverReset || s.retry
        };
        if finished {
            CacheCreator::do_callback(this, result);
            return;
        }
        {
            let mut s = this.borrow_mut();
            s.retry = true;
            s.created_cache = None;
        }
        if this.borrow().file_operations.is_none() {
            let (env, factory) = {
                let s = this.borrow();
                (s.env.clone(), s.file_operations_factory.clone())
            };
            let runner = env.current_task_runner();
            let operations: Box<dyn BackendFileOperations> = match factory {
                Some(factory) => factory.create(runner),
                None => Box::new(TrivialFileOperations::new(env.file_system(), runner)),
            };
            this.borrow_mut().file_operations = Some(operations);
        }
        let handle = this.clone();
        let mut s = this.borrow_mut();
        let path = s.path.clone();
        if let Some(operations) = s.file_operations.as_mut() {
            operations.cleanup_directory(
                &path,
                Box::new(move |cleanup_result| {
                    CacheCreator::on_cache_cleanup_complete(&handle, result, cleanup_result);
                }),
            );
        }
    }

    /// `CacheCreator::OnCacheCleanupComplete`.
    fn on_cache_cleanup_complete(
        this: &Rc<RefCell<CacheCreator>>,
        original_result: i32,
        cleanup_result: bool,
    ) {
        if !cleanup_result {
            CacheCreator::do_callback(this, original_result);
            return;
        }
        CacheCreator::run(this);
    }
}

/// `TrivialFileEnumerator`: the enumerator of a file system directory.
struct TrivialFileEnumerator {
    enumerator: Box<dyn SimpleFileEnumerator>,
}

impl FileEnumerator for TrivialFileEnumerator {
    fn next(&mut self) -> Option<FileEnumerationEntry> {
        self.enumerator.next()
    }

    fn has_error(&self) -> bool {
        self.enumerator.has_error()
    }
}

/// `UnboundTrivialFileOperations`.
pub struct UnboundTrivialFileOperations {
    file_system: Rc<dyn FileSystem>,
}

impl UnboundBackendFileOperations for UnboundTrivialFileOperations {
    fn bind(&mut self, task_runner: Rc<dyn SequencedTaskRunner>) -> Box<dyn BackendFileOperations> {
        Box::new(TrivialFileOperations::new(
            self.file_system.clone(),
            task_runner,
        ))
    }
}

/// `disk_cache::TrivialFileOperations`: the file operations that call the
/// file system directly. The sequence checks and the `DCHECK`s on absolute
/// paths and on `bound_` are debug checks, and are not ported.
pub struct TrivialFileOperations {
    file_system: Rc<dyn FileSystem>,
    /// The sequence of the caller. Used to post the empty-path callback.
    task_runner: Rc<dyn SequencedTaskRunner>,
}

impl TrivialFileOperations {
    /// `TrivialFileOperations()`. The operations use `file_system`, and post
    /// their callbacks to `task_runner`.
    pub fn new(file_system: Rc<dyn FileSystem>, task_runner: Rc<dyn SequencedTaskRunner>) -> Self {
        Self {
            file_system,
            task_runner,
        }
    }
}

impl BackendFileOperations for TrivialFileOperations {
    fn create_directory(&mut self, path: &Path) -> bool {
        if path.as_os_str().is_empty() {
            return false;
        }
        self.file_system.create_directory(path)
    }

    fn path_exists(&mut self, path: &Path) -> bool {
        if path.as_os_str().is_empty() {
            return false;
        }
        self.file_system.path_exists(path)
    }

    fn directory_exists(&mut self, path: &Path) -> bool {
        self.file_system.directory_exists(path)
    }

    fn open_file(&mut self, path: &Path, flags: u32) -> Box<dyn CacheFile> {
        self.file_system.open_file(path, flags)
    }

    fn delete_file(&mut self, path: &Path, mode: DeleteFileMode) -> bool {
        match mode {
            DeleteFileMode::Default => self.file_system.delete_file(path),
            DeleteFileMode::EnsureImmediateAvailability => {
                self.file_system.simple_cache_delete_file(path)
            }
        }
    }

    fn replace_file(&mut self, from_path: &Path, to_path: &Path, error: &mut FileError) -> bool {
        self.file_system.replace_file(from_path, to_path, error)
    }

    fn get_file_info(&mut self, path: &Path) -> Option<FileInfo> {
        self.file_system.get_file_info(path)
    }

    fn enumerate_files(&mut self, path: &Path) -> Box<dyn FileEnumerator> {
        Box::new(TrivialFileEnumerator {
            enumerator: self.file_system.enumerate_files(path),
        })
    }

    fn cleanup_directory(&mut self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
        if path.as_os_str().is_empty() {
            // The callback is posted, not run here, as in C++.
            self.task_runner
                .post_task(Box::new(move || callback(false)));
            return;
        }
        self.file_system.cleanup_directory(path, callback);
    }

    fn unbind(&mut self) -> Box<dyn UnboundBackendFileOperations> {
        Box::new(UnboundTrivialFileOperations {
            file_system: self.file_system.clone(),
        })
    }

    fn is_encrypted(&self) -> bool {
        false
    }
}

/// `disk_cache::TrivialFileOperationsFactory`.
pub struct TrivialFileOperationsFactory {
    file_system: Rc<dyn FileSystem>,
}

impl TrivialFileOperationsFactory {
    /// `TrivialFileOperationsFactory()`.
    pub fn new(file_system: Rc<dyn FileSystem>) -> Self {
        Self { file_system }
    }
}

impl BackendFileOperationsFactory for TrivialFileOperationsFactory {
    fn create(&self, task_runner: Rc<dyn SequencedTaskRunner>) -> Box<dyn BackendFileOperations> {
        Box::new(TrivialFileOperations::new(
            self.file_system.clone(),
            task_runner,
        ))
    }

    fn create_unbound(&self) -> Box<dyn UnboundBackendFileOperations> {
        Box::new(UnboundTrivialFileOperations {
            file_system: self.file_system.clone(),
        })
    }
}

/// The arguments of `CreateCacheBackend`.
pub struct CacheBackendParams {
    pub cache_type: CacheType,
    pub backend_type: BackendType,
    pub file_operations: Option<Rc<dyn BackendFileOperationsFactory>>,
    pub path: PathBuf,
    pub max_bytes: i64,
    pub reset_handling: ResetHandling,
    pub net_log: Option<Rc<NetLog>>,
    pub cache_encryption_delegate: Option<Rc<RefCell<dyn CacheEncryptionDelegate>>>,
}

/// `CreateCacheBackendImpl`. The memory cache is made at once. The other
/// caches are made by a `CacheCreator`, and the result is `ERR_IO_PENDING`.
///
/// The C++ `CHECK` that a disk cache has no post-cleanup callback is not a
/// `panic` here. The call returns `ERR_FAILED`, and `callback` is not run.
fn create_cache_backend_impl(
    env: Rc<dyn DiskCacheEnv>,
    params: CacheBackendParams,
    post_cleanup_callback: Option<OnceClosure>,
    callback: BackendResultCallback,
) -> BackendResult {
    if params.cache_type == CacheType::MemoryCache {
        let mem_backend = env
            .backend_creator()
            .create_mem_backend(params.max_bytes, params.net_log.as_deref());
        return match mem_backend {
            Some(mut mem_backend) => {
                if let Some(cb) = post_cleanup_callback {
                    mem_backend.set_post_cleanup_callback(cb);
                }
                BackendResult::make(mem_backend)
            }
            None => {
                if let Some(cb) = post_cleanup_callback {
                    env.current_task_runner().post_task(cb);
                }
                BackendResult::make_error(ERR_FAILED)
            }
        };
    }

    let had_post_cleanup_callback = post_cleanup_callback.is_some();
    if params.cache_type == CacheType::DiskCache && had_post_cleanup_callback {
        return BackendResult::make_error(ERR_FAILED);
    }

    let disk_cache_tracker_enabled = env.is_backend_cleanup_tracker_on_http_cache_enabled();
    let is_disk_cache = params.cache_type == CacheType::DiskCache;
    let creator = CacheCreator::new(
        env,
        params.path,
        params.reset_handling,
        params.max_bytes,
        params.cache_type,
        params.backend_type,
        params.file_operations,
        params.net_log,
        params.cache_encryption_delegate,
        post_cleanup_callback,
        callback,
    );
    if is_disk_cache && !disk_cache_tracker_enabled {
        CacheCreator::init_encryption_and_run(&creator);
    } else {
        CacheCreator::try_create_cleanup_tracker_and_run(&creator);
    }
    BackendResult::make_error(ERR_IO_PENDING)
}

/// `CreateCacheBackend`, without a post-cleanup callback.
pub fn create_cache_backend(
    env: Rc<dyn DiskCacheEnv>,
    params: CacheBackendParams,
    callback: BackendResultCallback,
) -> BackendResult {
    create_cache_backend_impl(env, params, None, callback)
}

/// `CreateCacheBackend`, with a post-cleanup callback. It runs after the
/// backend has been cleaned up.
pub fn create_cache_backend_with_post_cleanup(
    env: Rc<dyn DiskCacheEnv>,
    params: CacheBackendParams,
    post_cleanup_callback: OnceClosure,
    callback: BackendResultCallback,
) -> BackendResult {
    create_cache_backend_impl(env, params, Some(post_cleanup_callback), callback)
}

/// `FlushCacheThreadForTesting`.
pub fn flush_cache_thread_for_testing(env: &dyn DiskCacheEnv) {
    env.flush_thread_pool_for_testing();
    env.flush_backends_for_testing();
}

/// `FlushCacheThreadAsynchronouslyForTesting`. `callback` runs after both
/// flushes have finished.
pub fn flush_cache_thread_asynchronously_for_testing(
    env: &dyn DiskCacheEnv,
    callback: OnceClosure,
) {
    let barrier = barrier_closure(2, callback);
    let first = barrier.clone();
    let runner = env.current_task_runner();
    // `BindPostTaskToCurrentDefault`: the thread pool's result is posted.
    env.flush_thread_pool_async(Box::new(move || {
        runner.post_task(Box::new(move || first()));
    }));
    let second = barrier;
    env.flush_backends_async(Box::new(move || second()));
}

/// `WaitForBackendCleanupForTesting`. `callback` runs once the directory has
/// no cleanup in progress.
pub fn wait_for_backend_cleanup_for_testing(
    env: &dyn DiskCacheEnv,
    path: &Path,
    callback: OnceClosure,
) {
    let (callback_1, callback_2) = split_once_callback(callback);
    let runner = env.current_task_runner();
    // The tracker is dropped at once, which posts any waiting callbacks,
    // before `callback_2` is posted. This is the order in C++.
    let created = BackendCleanupTracker::try_create(path, runner.clone(), callback_1).is_some();
    if created {
        runner.post_task(callback_2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn range_result_defaults() {
        let default = RangeResult::default();
        assert_eq!(default.net_error, ERR_FAILED);
        assert_eq!(default.start, -1);
        assert_eq!(default.available_len, 0);
        assert_eq!(RangeResult::from_range(4, 8).net_error, OK);
        assert_eq!(RangeResult::from_range(4, 8).start, 4);
    }

    #[test]
    fn backend_result_error_has_no_backend() {
        let result = BackendResult::make_error(ERR_FAILED);
        assert_eq!(result.net_error, ERR_FAILED);
        assert!(result.backend.is_none());
    }

    #[test]
    fn barrier_runs_callback_after_all_closures() {
        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        let barrier = barrier_closure(2, Box::new(move || flag.set(true)));
        barrier();
        assert!(!ran.get());
        barrier();
        assert!(ran.get());
        barrier();
        assert!(ran.get());
    }

    #[test]
    fn split_once_callback_runs_only_the_first_call() {
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        let (first, second) = split_once_callback(Box::new(move || c.set(c.get() + 1)));
        first();
        second();
        assert_eq!(count.get(), 1);
    }

    /// A runner that keeps its tasks until `run_until_idle`.
    #[derive(Default)]
    struct TestRunner(RefCell<Vec<OnceClosure>>);

    impl SequencedTaskRunner for TestRunner {
        fn post_task(&self, task: OnceClosure) {
            self.0.borrow_mut().push(task);
        }
    }

    impl TestRunner {
        fn run_until_idle(&self) {
            loop {
                let tasks = self.0.take();
                if tasks.is_empty() {
                    return;
                }
                tasks.into_iter().for_each(|task| task());
            }
        }
    }

    /// What the fakes do, and what was called.
    #[derive(Default)]
    struct World {
        runner: Rc<TestRunner>,
        /// The results of the `Init` calls, in order.
        init_results: RefCell<Vec<i32>>,
        cleanup_fails: Cell<bool>,
        log: RefCell<Vec<&'static str>>,
    }

    struct FakeBackend {
        world: Rc<World>,
        cache_type: CacheType,
        _tracker: Option<Rc<BackendCleanupTracker>>,
    }

    impl InitBackend for FakeBackend {
        fn init(&mut self, callback: Box<dyn FnOnce(i32)>) {
            let result = self.world.init_results.borrow_mut().remove(0);
            self.world
                .runner
                .post_task(Box::new(move || callback(result)));
        }
        fn set_max_size(&mut self, max_bytes: i64) -> bool {
            max_bytes >= 0
        }
    }

    #[rustfmt::skip]
    impl Backend for FakeBackend {
        fn get_cache_type(&self) -> CacheType { self.cache_type }
        fn get_entry_count(&self, _: GetEntryCountCallback) -> Result<i32, Error> { Ok(0) }
        fn open_or_create_entry(&mut self, _: &[u8], _: net_base_s2::request_priority::RequestPriority, _: EntryResultCallback) -> EntryResult { EntryResult::default() }
        fn open_entry(&mut self, _: &[u8], _: net_base_s2::request_priority::RequestPriority, _: EntryResultCallback) -> EntryResult { EntryResult::default() }
        fn create_entry(&mut self, _: &[u8], _: net_base_s2::request_priority::RequestPriority, _: EntryResultCallback) -> EntryResult { EntryResult::default() }
        fn doom_entry(&mut self, _: &[u8], _: net_base_s2::request_priority::RequestPriority, _: CompletionOnceCallback) -> Error { ERR_FAILED }
        fn doom_all_entries(&mut self, _: CompletionOnceCallback) -> Error { OK }
        fn doom_entries_between(&mut self, _: Time, _: Time, _: CompletionOnceCallback) -> Error { OK }
        fn doom_entries_since(&mut self, _: Time, _: CompletionOnceCallback) -> Error { OK }
        fn calculate_size_of_all_entries(&mut self, _: Box<dyn FnOnce(i64)>) -> i64 { 0 }
        fn create_iterator(&mut self) -> Box<dyn BackendIterator> { panic!("not used") }
        fn get_stats(&mut self, _: &mut Vec<(Vec<u8>, Vec<u8>)>) {}
        fn on_external_cache_hit(&mut self, _: &[u8]) {}
        fn max_file_size(&self) -> i64 { 0 }
        fn set_max_bytes(&mut self, _: i64) {}
        fn get_max_bytes_for_testing(&self) -> i64 { 0 }
    }

    #[rustfmt::skip]
    impl FileSystem for World {
        fn create_directory(&self, _: &Path) -> bool { true }
        fn path_exists(&self, _: &Path) -> bool { true }
        fn directory_exists(&self, _: &Path) -> bool { true }
        fn open_file(&self, _: &Path, _: u32) -> Box<dyn CacheFile> { panic!("not used") }
        fn delete_file(&self, _: &Path) -> bool { true }
        fn simple_cache_delete_file(&self, _: &Path) -> bool { true }
        fn replace_file(&self, _: &Path, _: &Path, _: &mut FileError) -> bool { true }
        fn get_file_info(&self, _: &Path) -> Option<FileInfo> { None }
        fn enumerate_files(&self, _: &Path) -> Box<dyn SimpleFileEnumerator> { panic!("not used") }
        fn cleanup_directory(&self, _: &Path, callback: Box<dyn FnOnce(bool)>) {
            self.log.borrow_mut().push("cleanup");
            let result = !self.cleanup_fails.get();
            self.runner.post_task(Box::new(move || callback(result)));
        }
    }

    struct Hasher;

    impl CacheEntryHasher for Hasher {
        fn get_entry_hash_key(&self, _key: &[u8]) -> u64 {
            0
        }
    }

    struct TestEnv(Rc<World>);

    #[rustfmt::skip]
    impl DiskCacheEnv for TestEnv {
        fn current_task_runner(&self) -> Rc<dyn SequencedTaskRunner> { self.0.runner.clone() }
        fn ticks_now(&self) -> TimeDelta { TimeDelta::ZERO }
        fn record_histogram_time(&self, _: &str, _: TimeDelta) { self.0.log.borrow_mut().push("time"); }
        fn file_system(&self) -> Rc<dyn FileSystem> { self.0.clone() }
        fn backend_creator(&self) -> Rc<dyn BackendCreator> { Rc::new(TestEnv(self.0.clone())) }
        fn trivial_cache_entry_hasher(&self) -> Box<dyn CacheEntryHasher> { Box::new(Hasher) }
        fn is_backend_cleanup_tracker_on_http_cache_enabled(&self) -> bool { false }
        fn flush_thread_pool_for_testing(&self) {}
        fn flush_thread_pool_async(&self, callback: OnceClosure) { callback(); }
        fn flush_backends_for_testing(&self) {}
        fn flush_backends_async(&self, callback: OnceClosure) { callback(); }
    }

    impl BackendCreator for TestEnv {
        fn create_mem_backend(
            &self,
            _max_bytes: i64,
            _net_log: Option<&NetLog>,
        ) -> Option<Box<dyn MemBackend>> {
            None
        }
        fn create_simple_backend(
            &self,
            _factory: Option<Rc<dyn BackendFileOperationsFactory>>,
            _path: &Path,
            tracker: Option<Rc<BackendCleanupTracker>>,
            _max_bytes: i64,
            cache_type: CacheType,
            _hasher: Box<dyn CacheEntryHasher>,
            _net_log: Option<&NetLog>,
        ) -> Box<dyn InitBackend> {
            self.0.log.borrow_mut().push("simple");
            Box::new(FakeBackend {
                world: self.0.clone(),
                cache_type,
                _tracker: tracker,
            })
        }
        fn create_blockfile_backend(
            &self,
            _path: &Path,
            tracker: Option<Rc<BackendCleanupTracker>>,
            cache_type: CacheType,
            _net_log: Option<&NetLog>,
        ) -> Box<dyn InitBackend> {
            self.0.log.borrow_mut().push("blockfile");
            Box::new(FakeBackend {
                world: self.0.clone(),
                cache_type,
                _tracker: tracker,
            })
        }
    }

    type SharedResult = Rc<RefCell<Option<BackendResult>>>;

    fn start(
        world: &Rc<World>,
        cache_type: CacheType,
        backend_type: BackendType,
        reset_handling: ResetHandling,
        max_bytes: i64,
    ) -> SharedResult {
        let result = SharedResult::default();
        let slot = result.clone();
        let params = CacheBackendParams {
            cache_type,
            backend_type,
            file_operations: None,
            path: PathBuf::from("/cache"),
            max_bytes,
            reset_handling,
            net_log: None,
            cache_encryption_delegate: None,
        };
        let env = Rc::new(TestEnv(world.clone()));
        let pending = create_cache_backend(
            env,
            params,
            Box::new(move |result| *slot.borrow_mut() = Some(result)),
        );
        assert_eq!(pending.net_error, ERR_IO_PENDING);
        result
    }

    /// The net error of a creation, and whether there is a backend.
    fn outcome(result: &SharedResult) -> (Error, bool) {
        let result = result.borrow();
        let result = result.as_ref().expect("the callback has run");
        (result.net_error, result.backend.is_some())
    }

    #[test]
    fn cache_creator_retries_once_after_a_cleanup() {
        // Reset handling, results of Init, cleanup fails, outcome, calls.
        type Case = (
            ResetHandling,
            &'static [i32],
            bool,
            (Error, bool),
            &'static [&'static str],
        );
        let cases: [Case; 6] = [
            (
                ResetHandling::NeverReset,
                &[OK],
                false,
                (OK, true),
                &["blockfile", "time"],
            ),
            (
                ResetHandling::NeverReset,
                &[ERR_FAILED],
                false,
                (ERR_FAILED, false),
                &["blockfile"],
            ),
            (
                ResetHandling::ResetOnError,
                &[ERR_FAILED, OK],
                false,
                (OK, true),
                &["blockfile", "cleanup", "blockfile", "time"],
            ),
            (
                ResetHandling::ResetOnError,
                &[ERR_FAILED, ERR_FAILED],
                false,
                (ERR_FAILED, false),
                &["blockfile", "cleanup", "blockfile"],
            ),
            (
                ResetHandling::Reset,
                &[OK],
                false,
                (OK, true),
                &["cleanup", "blockfile", "time"],
            ),
            (
                ResetHandling::Reset,
                &[],
                true,
                (ERR_FAILED, false),
                &["cleanup"],
            ),
        ];
        for (reset_handling, init_results, cleanup_fails, expected, calls) in cases {
            let world = Rc::new(World::default());
            *world.init_results.borrow_mut() = init_results.to_vec();
            world.cleanup_fails.set(cleanup_fails);
            let result = start(
                &world,
                CacheType::DiskCache,
                BackendType::CacheBackendDefault,
                reset_handling,
                0,
            );
            assert!(result.borrow().is_none());
            world.runner.run_until_idle();
            assert_eq!(outcome(&result), expected);
            assert_eq!(*world.log.borrow(), calls);
        }
    }

    #[test]
    fn cache_creator_refuses_a_bad_size() {
        let world = Rc::new(World::default());
        let result = start(
            &world,
            CacheType::DiskCache,
            BackendType::CacheBackendBlockfile,
            ResetHandling::NeverReset,
            -1,
        );
        world.runner.run_until_idle();
        assert_eq!(outcome(&result), (ERR_FAILED, false));
    }

    #[test]
    fn a_second_cache_waits_for_the_first() {
        let world = Rc::new(World::default());
        *world.init_results.borrow_mut() = vec![OK, OK];
        let start = || {
            start(
                &world,
                CacheType::AppCache,
                BackendType::CacheBackendSimple,
                ResetHandling::NeverReset,
                0,
            )
        };
        let first = start();
        let second = start();
        world.runner.run_until_idle();
        assert_eq!(outcome(&first), (OK, true));
        assert!(second.borrow().is_none());
        // The first backend holds the tracker of the directory.
        first.take();
        world.runner.run_until_idle();
        assert_eq!(outcome(&second), (OK, true));
    }

    #[test]
    fn flush_waits_for_the_posted_task() {
        let world = Rc::new(World::default());
        let done = Rc::new(Cell::new(false));
        let flag = done.clone();
        flush_cache_thread_asynchronously_for_testing(
            &TestEnv(world.clone()),
            Box::new(move || flag.set(true)),
        );
        assert!(!done.get());
        world.runner.run_until_idle();
        assert!(done.get());
    }
}
