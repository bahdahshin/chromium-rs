// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/storage/service_worker/service_worker_disk_cache.h`
//! and `.cc`.
//!
//! A wrapper around the disk cache that holds the resources of service
//! workers. It creates, opens and dooms entries by key.
//!
//! The C++ class is a single-sequence object that hands out raw pointers to
//! its entries. Here the cache is shared through an `Rc`, and the state that
//! the callbacks of the backend touch is behind a `RefCell`. Callbacks are
//! never run while that borrow is held. Open entries are tracked in a map
//! from an id to a shared slot that holds the backend entry, so that
//! `disable` can close the entries that are still open, as the C++ does.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use net_base_s2::net_error_list::{Error, ERR_ABORTED, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::cache_type::{BackendType, CacheType};
use net_base_s4::io_buffer::IOBuffer;
use net_http_s4::disk_cache::{
    self, Backend, BackendResult, BackendResultCallback, CacheBackendParams, DiskCacheEnv, Entry,
    EntryResult, EntryResultCallback, ResetHandling,
};

/// `ServiceWorkerDiskCache::EntryCallback`: called with the result and the
/// entry, which is only set when the result is `OK`.
pub type EntryCallback = Box<dyn FnOnce(Error, Option<Box<ServiceWorkerDiskCacheEntry>>)>;

/// The backend entry that an open `ServiceWorkerDiskCacheEntry` holds, shared
/// with the cache. `None` once the entry has been closed or abandoned.
type EntrySlot = Rc<RefCell<Option<Box<dyn Entry>>>>;

/// Closes the backend entry of `slot`, if it is still open. Returns whether
/// there was one.
fn close_slot(slot: &EntrySlot) -> bool {
    let entry = slot.borrow_mut().take();
    match entry {
        Some(mut entry) => {
            entry.close();
            true
        }
        None => false,
    }
}

/// A thin wrapper around a `disk_cache::Entry`. The entry is closed when this
/// wrapper is dropped.
pub struct ServiceWorkerDiskCacheEntry {
    id: u64,
    slot: EntrySlot,
    cache: Weak<ServiceWorkerDiskCache>,
}

impl ServiceWorkerDiskCacheEntry {
    /// `ServiceWorkerDiskCacheEntry::Read`: see `disk_cache::Entry::ReadData`.
    /// Returns `ERR_ABORTED` once the entry has been abandoned.
    pub fn read(
        &self,
        index: i32,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        match self.slot.borrow_mut().as_mut() {
            None => ERR_ABORTED,
            Some(entry) => entry.read_data(index, offset, buf, buf_len, callback),
        }
    }

    /// `ServiceWorkerDiskCacheEntry::Write`: see `disk_cache::Entry::WriteData`,
    /// which truncates. Returns `ERR_ABORTED` once the entry has been
    /// abandoned.
    pub fn write(
        &self,
        index: i32,
        offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        const TRUNCATE: bool = true;
        match self.slot.borrow_mut().as_mut() {
            None => ERR_ABORTED,
            Some(entry) => entry.write_data(index, offset, buf, buf_len, callback, TRUNCATE),
        }
    }

    /// `ServiceWorkerDiskCacheEntry::GetSize`: the data size, or 0 once the
    /// entry has been abandoned.
    pub fn get_size(&self, index: i32) -> i64 {
        self.slot
            .borrow()
            .as_ref()
            .map_or(0, |entry| entry.get_data_size(index))
    }

    /// Closes the backend entry without removing this wrapper from the cache.
    /// Only the cache calls this, in `ServiceWorkerDiskCache::disable`.
    pub fn abandon(&self) {
        close_slot(&self.slot);
    }
}

impl Drop for ServiceWorkerDiskCacheEntry {
    fn drop(&mut self) {
        if close_slot(&self.slot) {
            if let Some(cache) = self.cache.upgrade() {
                cache.remove_open_entry(self.id);
            }
        }
    }
}

/// An operation that waits until the backend is initialized.
enum PendingCall {
    Create(i64, EntryCallback),
    Open(i64, EntryCallback),
    Doom(i64, CompletionOnceCallback),
}

/// `CreateBackendCallbackShim`: passes the result of the backend creation to
/// the cache, unless the creation was cancelled.
struct CreateBackendCallbackShim {
    cache: RefCell<Option<Weak<ServiceWorkerDiskCache>>>,
}

impl CreateBackendCallbackShim {
    fn new(cache: Weak<ServiceWorkerDiskCache>) -> Rc<Self> {
        Rc::new(Self {
            cache: RefCell::new(Some(cache)),
        })
    }

    /// `Cancel()`: the result is dropped from now on.
    fn cancel(&self) {
        self.cache.borrow_mut().take();
    }

    /// `Callback(result)`.
    fn callback(&self, result: BackendResult) {
        let cache = self.cache.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(cache) = cache {
            cache.on_create_backend_complete(result);
        }
    }
}

/// The mutable state of the cache.
#[derive(Default)]
struct State {
    is_disabled: bool,
    is_waiting_to_initialize: bool,
    init_callback: Option<CompletionOnceCallback>,
    create_backend_callback: Option<Rc<CreateBackendCallbackShim>>,
    pending_calls: Vec<PendingCall>,
    next_call_id: u64,
    active_entry_calls: BTreeMap<u64, EntryCallback>,
    active_doom_calls: BTreeMap<u64, CompletionOnceCallback>,
    next_entry_id: u64,
    open_entries: BTreeMap<u64, EntrySlot>,
    disk_cache: Option<Box<dyn Backend>>,
}

/// A `net::DiskCache` wrapper for the cache that holds the resources of
/// service workers.
pub struct ServiceWorkerDiskCache {
    /// The environment that creates the backends. The C++ uses the globals of
    /// the disk cache instead.
    env: Rc<dyn DiskCacheEnv>,
    weak_self: Weak<ServiceWorkerDiskCache>,
    state: RefCell<State>,
}

impl ServiceWorkerDiskCache {
    /// `ServiceWorkerDiskCache()`. The cache is shared, so it is returned in an
    /// `Rc`. `env` creates the disk cache backends.
    pub fn new(env: Rc<dyn DiskCacheEnv>) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            env,
            weak_self: weak.clone(),
            state: RefCell::new(State::default()),
        })
    }

    /// `InitWithDiskBackend`: initializes a backend in `disk_cache_directory`.
    /// Returns the result if it is known now, or `ERR_IO_PENDING` and then
    /// `callback` gets the result.
    pub fn init_with_disk_backend(
        &self,
        disk_cache_directory: PathBuf,
        post_cleanup_callback: Box<dyn FnOnce()>,
        callback: CompletionOnceCallback,
    ) -> Error {
        self.init(
            CacheType::AppCache,
            disk_cache_directory,
            i64::MAX,
            Some(post_cleanup_callback),
            callback,
        )
    }

    /// `InitWithMemBackend`: initializes a memory-only backend, as used for
    /// incognito browsing.
    pub fn init_with_mem_backend(
        &self,
        mem_cache_size: i64,
        callback: CompletionOnceCallback,
    ) -> Error {
        self.init(
            CacheType::MemoryCache,
            PathBuf::new(),
            mem_cache_size,
            None,
            callback,
        )
    }

    /// `Disable()`: fails the pending operations with `ERR_ABORTED`, closes the
    /// open entries and releases the backend. Does nothing when already
    /// disabled.
    pub fn disable(&self) {
        if self.state.borrow().is_disabled {
            return;
        }
        let shim = {
            let mut state = self.state.borrow_mut();
            state.is_disabled = true;
            state.create_backend_callback.take()
        };
        if let Some(shim) = shim {
            shim.cancel();
            self.on_create_backend_complete(BackendResult::make_error(ERR_ABORTED));
        }

        // The file handles must be released, so that the service worker system
        // can be started again on the fly. Both the entries and the backend
        // hold them.
        let (entries, backend) = {
            let mut state = self.state.borrow_mut();
            (
                std::mem::take(&mut state.open_entries),
                state.disk_cache.take(),
            )
        };
        for slot in entries.values() {
            close_slot(slot);
        }
        drop(backend);
    }

    /// `is_disabled()`.
    pub fn is_disabled(&self) -> bool {
        self.state.borrow().is_disabled
    }

    /// `CreateEntry`: creates the entry for `key`, or fails when disabled.
    pub fn create_entry(&self, key: i64, callback: EntryCallback) {
        if self.state.borrow().is_disabled {
            callback(ERR_ABORTED, None);
            return;
        }
        if self.is_initializing_or_waiting_to_initialize() {
            self.state
                .borrow_mut()
                .pending_calls
                .push(PendingCall::Create(key, callback));
            return;
        }
        self.start_entry_call(key, callback, EntryOperation::Create);
    }

    /// `OpenEntry`: opens the entry for `key`, or fails when disabled.
    pub fn open_entry(&self, key: i64, callback: EntryCallback) {
        if self.state.borrow().is_disabled {
            callback(ERR_ABORTED, None);
            return;
        }
        if self.is_initializing_or_waiting_to_initialize() {
            self.state
                .borrow_mut()
                .pending_calls
                .push(PendingCall::Open(key, callback));
            return;
        }
        self.start_entry_call(key, callback, EntryOperation::Open);
    }

    /// `DoomEntry`: dooms the entry for `key`, or fails when disabled.
    pub fn doom_entry(&self, key: i64, callback: CompletionOnceCallback) {
        if self.state.borrow().is_disabled {
            callback(ERR_ABORTED);
            return;
        }
        if self.is_initializing_or_waiting_to_initialize() {
            self.state
                .borrow_mut()
                .pending_calls
                .push(PendingCall::Doom(key, callback));
            return;
        }
        let Some(_) = self.state.borrow().disk_cache.as_ref().map(|_| ()) else {
            callback(ERR_FAILED);
            return;
        };
        let call_id = self.get_next_call_id();
        self.state
            .borrow_mut()
            .active_doom_calls
            .insert(call_id, callback);
        let weak = self.weak_self.clone();
        let on_doomed: CompletionOnceCallback = Box::new(move |net_error| {
            if let Some(cache) = weak.upgrade() {
                cache.did_doom_entry(call_id, net_error);
            }
        });
        let key = key.to_string().into_bytes();
        let net_error = self
            .with_backend(|backend| backend.doom_entry(&key, RequestPriority::Highest, on_doomed))
            .unwrap_or(ERR_FAILED);
        if net_error != ERR_IO_PENDING {
            self.did_doom_entry(call_id, net_error);
        }
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<ServiceWorkerDiskCache> {
        self.weak_self.clone()
    }

    /// `set_is_waiting_to_initialize`.
    pub fn set_is_waiting_to_initialize(&self, is_waiting_to_initialize: bool) {
        self.state.borrow_mut().is_waiting_to_initialize = is_waiting_to_initialize;
    }

    /// `is_initializing_or_waiting_to_initialize()`.
    fn is_initializing_or_waiting_to_initialize(&self) -> bool {
        let state = self.state.borrow();
        state.create_backend_callback.is_some() || state.is_waiting_to_initialize
    }

    /// `Init`: starts creating the backend. Returns the result when it is known
    /// at once, and otherwise `ERR_IO_PENDING` with `callback` to be run later.
    fn init(
        &self,
        cache_type: CacheType,
        cache_directory: PathBuf,
        cache_size: i64,
        post_cleanup_callback: Option<Box<dyn FnOnce()>>,
        callback: CompletionOnceCallback,
    ) -> Error {
        let shim = CreateBackendCallbackShim::new(self.weak_self.clone());
        {
            let mut state = self.state.borrow_mut();
            debug_assert!(
                state.create_backend_callback.is_none()
                    && !state.is_waiting_to_initialize
                    && state.disk_cache.is_none()
            );
            state.is_disabled = false;
            state.create_backend_callback = Some(Rc::clone(&shim));
        }

        let params = CacheBackendParams {
            cache_type,
            backend_type: BackendType::CacheBackendSimple,
            file_operations: None,
            path: cache_directory,
            max_bytes: cache_size,
            reset_handling: ResetHandling::NeverReset,
            net_log: None,
            cache_encryption_delegate: None,
        };
        let callback_shim = Rc::clone(&shim);
        let on_created: BackendResultCallback =
            Box::new(move |result| callback_shim.callback(result));
        let result = match post_cleanup_callback {
            Some(post_cleanup) => disk_cache::create_cache_backend_with_post_cleanup(
                Rc::clone(&self.env),
                params,
                post_cleanup,
                on_created,
            ),
            None => disk_cache::create_cache_backend(Rc::clone(&self.env), params, on_created),
        };

        let net_error = result.net_error;
        if net_error == ERR_IO_PENDING {
            self.state.borrow_mut().init_callback = Some(callback);
        } else {
            self.on_create_backend_complete(result);
        }
        net_error
    }

    /// `OnCreateBackendComplete`: keeps the backend, runs the init callback, and
    /// then the operations that waited for it.
    fn on_create_backend_complete(&self, result: BackendResult) {
        let (init_callback, pending_calls) = {
            let mut state = self.state.borrow_mut();
            if result.net_error == OK {
                state.disk_cache = result.backend;
            }
            state.create_backend_callback = None;
            (
                state.init_callback.take(),
                std::mem::take(&mut state.pending_calls),
            )
        };

        if let Some(init_callback) = init_callback {
            init_callback(result.net_error);
        }

        for call in pending_calls {
            match call {
                PendingCall::Create(key, callback) => self.create_entry(key, callback),
                PendingCall::Open(key, callback) => self.open_entry(key, callback),
                PendingCall::Doom(key, callback) => self.doom_entry(key, callback),
            }
        }
    }

    /// Creates or opens the entry for `key`, and waits for the backend's result.
    fn start_entry_call(&self, key: i64, callback: EntryCallback, operation: EntryOperation) {
        let has_backend = self.state.borrow().disk_cache.is_some();
        if !has_backend {
            callback(ERR_FAILED, None);
            return;
        }
        let call_id = self.get_next_call_id();
        self.state
            .borrow_mut()
            .active_entry_calls
            .insert(call_id, callback);

        let weak = self.weak_self.clone();
        let on_entry: EntryResultCallback = Box::new(move |result| {
            if let Some(cache) = weak.upgrade() {
                cache.did_get_entry_result(call_id, result);
            }
        });
        let key = key.to_string().into_bytes();
        let result = self
            .with_backend(|backend| match operation {
                EntryOperation::Create => {
                    backend.create_entry(&key, RequestPriority::Highest, on_entry)
                }
                EntryOperation::Open => {
                    backend.open_entry(&key, RequestPriority::Highest, on_entry)
                }
            })
            .unwrap_or_else(|| EntryResult::make_error(ERR_FAILED));
        if result.net_error() != ERR_IO_PENDING {
            self.did_get_entry_result(call_id, result);
        }
    }

    /// Runs `f` with the backend, if there is one. The state is borrowed while
    /// `f` runs, so `f` must not call back into the cache.
    fn with_backend<R>(&self, f: impl FnOnce(&mut dyn Backend) -> R) -> Option<R> {
        let mut state = self.state.borrow_mut();
        state.disk_cache.as_mut().map(|backend| f(backend.as_mut()))
    }

    /// `GetNextCallId()`.
    fn get_next_call_id(&self) -> u64 {
        let mut state = self.state.borrow_mut();
        let call_id = state.next_call_id;
        state.next_call_id = state.next_call_id.wrapping_add(1);
        call_id
    }

    /// `DidGetEntryResult`: runs the callback of a create or open call.
    ///
    /// # Panics
    ///
    /// Panics if `call_id` is not an active call (the C++ `CHECK`).
    fn did_get_entry_result(&self, call_id: u64, result: EntryResult) {
        let callback = self.state.borrow_mut().active_entry_calls.remove(&call_id);
        let Some(callback) = callback else {
            panic!("ServiceWorkerDiskCache: no active entry call {call_id}");
        };
        let mut result = result;
        let net_error = result.net_error();
        let entry = if net_error == OK {
            result
                .release_entry()
                .map(|disk_entry| self.wrap_entry(disk_entry))
        } else {
            None
        };
        callback(net_error, entry);
    }

    /// `DidDoomEntry`: runs the callback of a doom call.
    ///
    /// # Panics
    ///
    /// Panics if `call_id` is not an active call (the C++ `CHECK`).
    fn did_doom_entry(&self, call_id: u64, net_error: Error) {
        let callback = self.state.borrow_mut().active_doom_calls.remove(&call_id);
        let Some(callback) = callback else {
            panic!("ServiceWorkerDiskCache: no active doom call {call_id}");
        };
        callback(net_error);
    }

    /// Makes the entry wrapper of `disk_entry`, and records it as open.
    /// The C++ constructor of `ServiceWorkerDiskCacheEntry` does this.
    fn wrap_entry(&self, disk_entry: Box<dyn Entry>) -> Box<ServiceWorkerDiskCacheEntry> {
        let slot: EntrySlot = Rc::new(RefCell::new(Some(disk_entry)));
        let id = {
            let mut state = self.state.borrow_mut();
            let id = state.next_entry_id;
            state.next_entry_id = state.next_entry_id.wrapping_add(1);
            state.open_entries.insert(id, Rc::clone(&slot));
            id
        };
        Box::new(ServiceWorkerDiskCacheEntry {
            id,
            slot,
            cache: self.weak_self.clone(),
        })
    }

    /// `RemoveOpenEntry`: called when an entry wrapper closes its entry.
    fn remove_open_entry(&self, id: u64) {
        self.state.borrow_mut().open_entries.remove(&id);
    }
}

/// Which backend call a create or open call makes.
#[derive(Clone, Copy)]
enum EntryOperation {
    Create,
    Open,
}

impl Drop for ServiceWorkerDiskCache {
    fn drop(&mut self) {
        self.disable();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, VecDeque};
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    use chromium_base::time::{Time, TimeDelta};
    use net_base_s2::net_error_list::{ERR_ABORTED, ERR_FAILED, OK};
    use net_base_s2::request_priority::RequestPriority;
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s4::cache_type::CacheType;
    use net_base_s4::io_buffer::IOBuffer;
    use net_http_s4::backend_cleanup_tracker::BackendCleanupTracker;
    use net_http_s4::disk_cache::Backend;
    use net_http_s4::disk_cache::{
        BackendCreator, BackendFileOperationsFactory, BackendIterator, DiskCacheEnv, Entry,
        EntryResult, EntryResultCallback, FileSystem, GetEntryCountCallback, InitBackend,
        MemBackend, RangeResult, RangeResultCallback,
    };
    use net_http_s4::external::{OnceClosure, SequencedTaskRunner};
    use net_http_s4::trivial_cache_entry_hasher::CacheEntryHasher;
    use net_log_s1::net_log::NetLog;

    use super::*;

    fn unused_in_these_tests(what: &str) -> ! {
        panic!("{what} is not used by the service worker disk cache tests")
    }

    /// Runs the posted tasks in order. Stands in for the disk cache thread, so
    /// the tests wait for it with `run_until_idle`.
    #[derive(Default)]
    struct FakeRunner {
        tasks: RefCell<VecDeque<OnceClosure>>,
    }

    impl FakeRunner {
        fn run_until_idle(&self) {
            loop {
                let task = self.tasks.borrow_mut().pop_front();
                match task {
                    Some(task) => task(),
                    None => break,
                }
            }
        }
    }

    impl SequencedTaskRunner for FakeRunner {
        fn post_task(&self, task: OnceClosure) {
            self.tasks.borrow_mut().push_back(task);
        }
    }

    /// Hashes every key to the same value. The fake backend ignores hashes.
    struct ZeroHasher;

    impl CacheEntryHasher for ZeroHasher {
        fn get_entry_hash_key(&self, _key: &[u8]) -> u64 {
            0
        }
    }

    /// The backend creator. It makes simple backends that write their files to
    /// their directory, as the real backend does, and that finish their
    /// initialization on the runner.
    struct FakeCreator {
        runner: Rc<FakeRunner>,
    }

    impl BackendCreator for FakeCreator {
        fn create_mem_backend(
            &self,
            _max_bytes: i64,
            _net_log: Option<&NetLog>,
        ) -> Option<Box<dyn MemBackend>> {
            None
        }

        fn create_simple_backend(
            &self,
            _file_operations_factory: Option<Rc<dyn BackendFileOperationsFactory>>,
            path: &Path,
            cleanup_tracker: Option<Rc<BackendCleanupTracker>>,
            _max_bytes: i64,
            _cache_type: CacheType,
            _cache_entry_hasher: Box<dyn CacheEntryHasher>,
            _net_log: Option<&NetLog>,
        ) -> Box<dyn InitBackend> {
            Box::new(FakeBackend {
                path: path.to_path_buf(),
                runner: Rc::clone(&self.runner),
                _cleanup_tracker: cleanup_tracker,
                entries: BTreeMap::new(),
            })
        }

        fn create_blockfile_backend(
            &self,
            _path: &Path,
            _cleanup_tracker: Option<Rc<BackendCleanupTracker>>,
            _cache_type: CacheType,
            _net_log: Option<&NetLog>,
        ) -> Box<dyn InitBackend> {
            unused_in_these_tests("BackendCreator::create_blockfile_backend")
        }
    }

    /// A simple backend that keeps its entries in memory. Opening a key that
    /// was not created, and creating one that exists, fail as in the real
    /// backend.
    struct FakeBackend {
        path: std::path::PathBuf,
        runner: Rc<FakeRunner>,
        _cleanup_tracker: Option<Rc<BackendCleanupTracker>>,
        entries: BTreeMap<Vec<u8>, ()>,
    }

    impl InitBackend for FakeBackend {
        fn init(&mut self, callback: Box<dyn FnOnce(i32)>) {
            // The real backend creates its files in the directory.
            let created = std::fs::create_dir_all(&self.path).is_ok()
                && std::fs::write(self.path.join("index"), b"index").is_ok();
            let net_error = if created { OK } else { ERR_FAILED };
            self.runner.post_task(Box::new(move || callback(net_error)));
        }
    }

    impl Backend for FakeBackend {
        fn get_cache_type(&self) -> CacheType {
            CacheType::DiskCache
        }

        fn create_entry(
            &mut self,
            key: &[u8],
            _priority: RequestPriority,
            _callback: EntryResultCallback,
        ) -> EntryResult {
            if self.entries.contains_key(key) {
                return EntryResult::make_error(ERR_FAILED);
            }
            self.entries.insert(key.to_vec(), ());
            EntryResult::make_created(Box::new(FakeEntry { key: key.to_vec() }))
        }

        fn open_entry(
            &mut self,
            key: &[u8],
            _priority: RequestPriority,
            _callback: EntryResultCallback,
        ) -> EntryResult {
            if !self.entries.contains_key(key) {
                return EntryResult::make_error(ERR_FAILED);
            }
            EntryResult::make_opened(Box::new(FakeEntry { key: key.to_vec() }))
        }

        fn doom_entry(
            &mut self,
            key: &[u8],
            _priority: RequestPriority,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            match self.entries.remove(key) {
                Some(()) => OK,
                None => ERR_FAILED,
            }
        }

        fn get_entry_count(&self, _callback: GetEntryCountCallback) -> Result<i32, Error> {
            unused_in_these_tests("Backend::get_entry_count")
        }
        fn open_or_create_entry(
            &mut self,
            _key: &[u8],
            _priority: net_base_s2::request_priority::RequestPriority,
            _callback: EntryResultCallback,
        ) -> EntryResult {
            unused_in_these_tests("Backend::open_or_create_entry")
        }
        fn doom_all_entries(&mut self, _callback: CompletionOnceCallback) -> Error {
            unused_in_these_tests("Backend::doom_all_entries")
        }
        fn doom_entries_between(
            &mut self,
            _initial_time: Time,
            _end_time: Time,
            _callback: CompletionOnceCallback,
        ) -> Error {
            unused_in_these_tests("Backend::doom_entries_between")
        }
        fn doom_entries_since(
            &mut self,
            _initial_time: Time,
            _callback: CompletionOnceCallback,
        ) -> Error {
            unused_in_these_tests("Backend::doom_entries_since")
        }
        fn calculate_size_of_all_entries(&mut self, _callback: Box<dyn FnOnce(i64)>) -> i64 {
            unused_in_these_tests("Backend::calculate_size_of_all_entries")
        }
        fn create_iterator(&mut self) -> Box<dyn BackendIterator> {
            unused_in_these_tests("Backend::create_iterator")
        }
        fn get_stats(&mut self, _stats: &mut Vec<(Vec<u8>, Vec<u8>)>) {
            unused_in_these_tests("Backend::get_stats")
        }
        fn on_external_cache_hit(&mut self, _key: &[u8]) {
            unused_in_these_tests("Backend::on_external_cache_hit")
        }
        fn max_file_size(&self) -> i64 {
            unused_in_these_tests("Backend::max_file_size")
        }
        fn set_max_bytes(&mut self, _max_bytes: i64) {
            unused_in_these_tests("Backend::set_max_bytes")
        }
        fn get_max_bytes_for_testing(&self) -> i64 {
            unused_in_these_tests("Backend::get_max_bytes_for_testing")
        }
    }

    /// An entry of the fake backend.
    struct FakeEntry {
        key: Vec<u8>,
    }

    impl Entry for FakeEntry {
        fn close(&mut self) {}

        fn get_key(&self) -> Vec<u8> {
            self.key.clone()
        }

        fn get_data_size(&self, _index: i32) -> i64 {
            0
        }

        fn doom(&mut self) {
            unused_in_these_tests("Entry::doom")
        }
        fn get_last_used(&self) -> Time {
            unused_in_these_tests("Entry::get_last_used")
        }
        fn read_data(
            &mut self,
            _index: i32,
            _offset: i64,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            unused_in_these_tests("Entry::read_data")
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
            unused_in_these_tests("Entry::write_data")
        }
        fn read_sparse_data(
            &mut self,
            _offset: i64,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            unused_in_these_tests("Entry::read_sparse_data")
        }
        fn write_sparse_data(
            &mut self,
            _offset: i64,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            unused_in_these_tests("Entry::write_sparse_data")
        }
        fn get_available_range(
            &mut self,
            _offset: i64,
            _len: i32,
            _callback: RangeResultCallback,
        ) -> RangeResult {
            unused_in_these_tests("Entry::get_available_range")
        }
        fn could_be_sparse(&self) -> bool {
            unused_in_these_tests("Entry::could_be_sparse")
        }
        fn cancel_sparse_io(&mut self) {
            unused_in_these_tests("Entry::cancel_sparse_io")
        }
        fn ready_for_sparse_io(&mut self, _callback: CompletionOnceCallback) -> Error {
            unused_in_these_tests("Entry::ready_for_sparse_io")
        }
        fn set_last_used_time_for_test(&mut self, _time: Time) {
            unused_in_these_tests("Entry::set_last_used_time_for_test")
        }
    }

    /// The environment of the tests.
    struct FakeEnv {
        runner: Rc<FakeRunner>,
        creator: Rc<FakeCreator>,
    }

    impl DiskCacheEnv for FakeEnv {
        fn current_task_runner(&self) -> Rc<dyn SequencedTaskRunner> {
            Rc::clone(&self.runner) as Rc<dyn SequencedTaskRunner>
        }

        fn ticks_now(&self) -> TimeDelta {
            TimeDelta::ZERO
        }

        fn record_histogram_time(&self, _name: &str, _time: TimeDelta) {}

        fn file_system(&self) -> Rc<dyn FileSystem> {
            unused_in_these_tests("DiskCacheEnv::file_system")
        }

        fn backend_creator(&self) -> Rc<dyn BackendCreator> {
            Rc::clone(&self.creator) as Rc<dyn BackendCreator>
        }

        fn trivial_cache_entry_hasher(&self) -> Box<dyn CacheEntryHasher> {
            Box::new(ZeroHasher)
        }

        /// The cleanup tracker is on, so the post-cleanup callback runs when the
        /// backend is gone.
        fn is_backend_cleanup_tracker_on_http_cache_enabled(&self) -> bool {
            true
        }

        fn flush_thread_pool_for_testing(&self) {
            self.runner.run_until_idle();
        }

        fn flush_thread_pool_async(&self, callback: OnceClosure) {
            self.runner.post_task(callback);
        }

        fn flush_backends_for_testing(&self) {}

        fn flush_backends_async(&self, callback: OnceClosure) {
            callback();
        }
    }

    static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

    /// The fixture: a cache in a new directory, which is removed at the end.
    struct Fixture {
        env: Rc<FakeEnv>,
        directory: std::path::PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let runner = Rc::new(FakeRunner::default());
            let creator = Rc::new(FakeCreator {
                runner: Rc::clone(&runner),
            });
            let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let directory = std::env::temp_dir().join(format!(
                "service-worker-disk-cache-test-{}-{id}",
                std::process::id()
            ));
            Self {
                env: Rc::new(FakeEnv { runner, creator }),
                directory,
            }
        }

        fn cache(&self) -> Rc<ServiceWorkerDiskCache> {
            ServiceWorkerDiskCache::new(Rc::clone(&self.env) as Rc<dyn DiskCacheEnv>)
        }

        fn flush_cache_tasks(&self) {
            net_http_s4::disk_cache::flush_cache_thread_for_testing(self.env.as_ref());
            self.env.runner.run_until_idle();
        }

        /// Starts the initialization and waits for it, as the C++ does with a
        /// run loop.
        fn initialize_disk_cache(&self, cache: &ServiceWorkerDiskCache) {
            let done = Rc::new(Cell::new(None));
            let done_seen = Rc::clone(&done);
            let rv = cache.init_with_disk_backend(
                self.directory.clone(),
                Box::new(|| {}),
                Box::new(move |rv| done_seen.set(Some(rv))),
            );
            assert_eq!(rv, net_base_s2::net_error_list::ERR_IO_PENDING);
            self.flush_cache_tasks();
            assert_eq!(done.get(), Some(OK));
        }

        /// The directory must be there and not empty, then it is deleted, so
        /// that it can be removed.
        fn check_and_delete_directory(&self) {
            assert!(self.directory.is_dir());
            let is_empty = std::fs::read_dir(&self.directory)
                .map(|mut entries| entries.next().is_none())
                .unwrap_or(true);
            assert!(!is_empty);
            assert!(std::fs::remove_dir_all(&self.directory).is_ok());
            assert!(!self.directory.exists());
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    /// Creates, opens and dooms the same key at once. Each callback runs.
    #[test]
    fn multiple_calls_for_same_key() {
        let fixture = Fixture::new();
        let cache = fixture.cache();
        let create_entry_called = Rc::new(Cell::new(false));
        let open_entry_called = Rc::new(Cell::new(false));
        let doom_entry_called = Rc::new(Cell::new(false));
        const KEY: i64 = 1;

        let create_called = Rc::clone(&create_entry_called);
        cache.create_entry(KEY, Box::new(move |_rv, _entry| create_called.set(true)));
        let open_called = Rc::clone(&open_entry_called);
        cache.open_entry(KEY, Box::new(move |_rv, _entry| open_called.set(true)));
        let doom_called = Rc::clone(&doom_entry_called);
        cache.doom_entry(KEY, Box::new(move |_rv| doom_called.set(true)));

        let done = Rc::new(Cell::new(None));
        let done_seen = Rc::clone(&done);
        let rv = cache.init_with_disk_backend(
            fixture.directory.clone(),
            Box::new(|| {}),
            Box::new(move |rv| done_seen.set(Some(rv))),
        );
        assert_eq!(rv, net_base_s2::net_error_list::ERR_IO_PENDING);
        fixture.flush_cache_tasks();

        assert!(create_entry_called.get());
        assert!(open_entry_called.get());
        assert!(doom_entry_called.get());
        assert_eq!(done.get(), Some(OK));
    }

    /// Disable while the backend is being created: the init callback and the
    /// queued calls all fail with `ERR_ABORTED`.
    #[test]
    fn disable_prior_to_init_completion() {
        let fixture = Fixture::new();
        let cache = fixture.cache();
        assert!(!cache.is_disabled());

        let callback_count = Rc::new(Cell::new(0));
        let init_count = Rc::clone(&callback_count);
        let rv = cache.init_with_disk_backend(
            fixture.directory.clone(),
            Box::new(|| {}),
            Box::new(move |rv| {
                assert_eq!(rv, ERR_ABORTED);
                init_count.set(init_count.get() + 1);
            }),
        );
        assert_eq!(rv, net_base_s2::net_error_list::ERR_IO_PENDING);

        let create_count = Rc::clone(&callback_count);
        cache.create_entry(
            1,
            Box::new(move |rv, entry| {
                assert_eq!(rv, ERR_ABORTED);
                assert!(entry.is_none());
                create_count.set(create_count.get() + 1);
            }),
        );
        let open_count = Rc::clone(&callback_count);
        cache.open_entry(
            2,
            Box::new(move |rv, entry| {
                assert_eq!(rv, ERR_ABORTED);
                assert!(entry.is_none());
                open_count.set(open_count.get() + 1);
            }),
        );
        let doom_count = Rc::clone(&callback_count);
        cache.doom_entry(
            3,
            Box::new(move |rv| {
                assert_eq!(rv, ERR_ABORTED);
                doom_count.set(doom_count.get() + 1);
            }),
        );

        // Pull the plug on all of that.
        assert!(!cache.is_disabled());
        cache.disable();
        assert!(cache.is_disabled());
        fixture.flush_cache_tasks();
        assert_eq!(callback_count.get(), 4);

        // The directory can be deleted at this point.
        fixture.check_and_delete_directory();
    }

    /// Once the backend is up, disabling makes every call fail.
    #[test]
    fn disable_after_initted() {
        let fixture = Fixture::new();
        let cache = fixture.cache();
        assert!(!cache.is_disabled());
        fixture.initialize_disk_cache(&cache);

        cache.disable();
        fixture.flush_cache_tasks();
        fixture.check_and_delete_directory();

        // Methods fail.
        let callback_count = Rc::new(Cell::new(0));
        let create_count = Rc::clone(&callback_count);
        cache.create_entry(
            1,
            Box::new(move |rv, entry| {
                assert_eq!(rv, ERR_ABORTED);
                assert!(entry.is_none());
                create_count.set(create_count.get() + 1);
            }),
        );
        let open_count = Rc::clone(&callback_count);
        cache.open_entry(
            2,
            Box::new(move |rv, entry| {
                assert_eq!(rv, ERR_ABORTED);
                assert!(entry.is_none());
                open_count.set(open_count.get() + 1);
            }),
        );
        let doom_count = Rc::clone(&callback_count);
        cache.doom_entry(
            3,
            Box::new(move |rv| {
                assert_eq!(rv, ERR_ABORTED);
                doom_count.set(doom_count.get() + 1);
            }),
        );
        fixture.flush_cache_tasks();
        assert_eq!(callback_count.get(), 3);
    }

    /// Disabling the cache and waiting for the cleanup callback: the backend
    /// is gone by then, and the directory can be deleted.
    #[test]
    fn cleanup_callback() {
        let fixture = Fixture::new();
        let cache = fixture.cache();
        assert!(!cache.is_disabled());

        let cleanup_done = Rc::new(Cell::new(false));
        let cleanup_seen = Rc::clone(&cleanup_done);
        let init_done = Rc::new(Cell::new(None));
        let init_seen = Rc::clone(&init_done);
        let rv = cache.init_with_disk_backend(
            fixture.directory.clone(),
            Box::new(move || cleanup_seen.set(true)),
            Box::new(move |rv| init_seen.set(Some(rv))),
        );
        assert_eq!(rv, net_base_s2::net_error_list::ERR_IO_PENDING);
        fixture.flush_cache_tasks();
        assert_eq!(init_done.get(), Some(OK));

        cache.disable();
        fixture.flush_cache_tasks();
        assert!(cleanup_done.get());

        // The directory can be deleted at this point.
        fixture.check_and_delete_directory();
    }
}
