// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_disk_cache.{h,cc}`.
//!
//! `SharedDictionaryDiskCache` wraps a disk cache backend. Requests made while
//! the backend is being created are queued, and run in order once it is ready
//! (or has failed).
//!
//! Differences from the C++:
//! - The C++ `WeakPtr` is a `Weak` of the shared state. The callbacks queued
//!   while initializing hold a `Weak`, so a callback whose owner is gone is
//!   dropped without being run, as the C++ queue is destroyed with its owner.
//! - The C++ `CreateCacheBackend` virtual method is the `CreateBackendFn`
//!   field. `new` uses `disk_cache::create_cache_backend` with the cache type
//!   `APP_CACHE` and the simple backend. Tests can pass their own function.
//! - The Android `ApplicationStatusListenerGetter` parameter is not here, since
//!   `disk_cache::ApplicationStatusListenerGetter` is not in the tree.
//! - The C++ `NOTREACHED()` in the `kBeforeInitialize` case falls through to
//!   the `kInitializing` case in release builds. That fall-through is kept here,
//!   with a `debug_assert!`.
//! - A backend that reports `OK` without a backend object is kept as
//!   initialized. The operations then fail with `ERR_FAILED`, where the C++
//!   code would hit a `DCHECK` and dereference null.

use std::cell::RefCell;
use std::path::Path;
use std::rc::{Rc, Weak};

use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::cache_type::{BackendType, CacheType};
use net_http_s4::disk_cache::{
    create_cache_backend, Backend, BackendFileOperationsFactory, BackendIterator, BackendResult,
    BackendResultCallback, CacheBackendParams, DiskCacheEnv, EntryResult, EntryResultCallback,
    ResetHandling,
};

/// The callback that gives an iterator, or `None` if there is no backend.
pub type CreateIteratorCallback = Box<dyn FnOnce(Option<Box<dyn BackendIterator>>)>;

/// `CreateCacheBackend`. Its default makes the real backend.
pub type CreateBackendFn = Box<
    dyn Fn(
        &Path,
        Option<Rc<dyn BackendFileOperationsFactory>>,
        BackendResultCallback,
    ) -> BackendResult,
>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    BeforeInitialize,
    Initializing,
    Initialized,
    Failed,
}

/// A request that waits for the backend.
type PendingTask = Box<dyn FnOnce()>;

struct Inner {
    state: State,
    backend: Option<Box<dyn Backend>>,
    pending_disk_cache_tasks: Vec<PendingTask>,
}

type Shared = Rc<RefCell<Inner>>;

/// `network::SharedDictionaryDiskCache`.
pub struct SharedDictionaryDiskCache {
    inner: Shared,
    create_cache_backend: CreateBackendFn,
}

/// The two callbacks that `split_once` returns.
pub(crate) type SplitOnce<T> = (Box<dyn FnOnce(T)>, Box<dyn FnOnce(T)>);

/// `SplitOnceCallback`: returns two callbacks that share `callback`. Whichever
/// one runs first takes it, and the other one does nothing.
pub(crate) fn split_once<T: 'static>(callback: Box<dyn FnOnce(T)>) -> SplitOnce<T> {
    let shared = Rc::new(RefCell::new(Some(callback)));
    let first_shared = Rc::clone(&shared);
    let first: Box<dyn FnOnce(T)> = Box::new(move |value: T| {
        let taken = first_shared.borrow_mut().take();
        if let Some(callback) = taken {
            callback(value);
        }
    });
    let second: Box<dyn FnOnce(T)> = Box::new(move |value: T| {
        let taken = shared.borrow_mut().take();
        if let Some(callback) = taken {
            callback(value);
        }
    });
    (first, second)
}

/// `RunTaskAndCallback` for a task that returns an `int`. The callback runs
/// now only if the task did not return `ERR_IO_PENDING`.
fn run_task_and_callback(
    task: impl FnOnce(CompletionOnceCallback) -> Error,
    callback: CompletionOnceCallback,
) {
    let (first, second) = split_once(callback);
    let result = task(first);
    if result != ERR_IO_PENDING {
        second(result);
    }
}

/// `RunTaksAndEntryResultCallback` (the C++ name is misspelled).
fn run_task_and_entry_result_callback(
    task: impl FnOnce(EntryResultCallback) -> EntryResult,
    callback: EntryResultCallback,
) {
    let (first, second) = split_once(callback);
    let result = task(first);
    if result.net_error() != ERR_IO_PENDING {
        second(result);
    }
}

/// `SharedDictionaryDiskCache::DidCreateBackend`.
fn did_create_backend(weak: &Weak<RefCell<Inner>>, result: BackendResult) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let tasks = {
        let mut inner = inner.borrow_mut();
        if result.net_error != OK {
            inner.state = State::Failed;
        } else {
            inner.state = State::Initialized;
            inner.backend = result.backend;
        }
        std::mem::take(&mut inner.pending_disk_cache_tasks)
    };
    drop(inner);
    for task in tasks {
        task();
        // A task may have deleted the cache. The rest of the tasks are dropped
        // without running, as in C++.
        if weak.upgrade().is_none() {
            return;
        }
    }
}

/// `OpenOrCreateEntry`, with the state of `inner`.
fn open_or_create_entry_impl(
    inner: &Shared,
    key: &str,
    create: bool,
    callback: EntryResultCallback,
) -> EntryResult {
    let mut state = inner.borrow_mut();
    match state.state {
        State::BeforeInitialize | State::Initializing => {
            debug_assert_ne!(state.state, State::BeforeInitialize);
            let weak = Rc::downgrade(inner);
            let key = key.to_owned();
            state.pending_disk_cache_tasks.push(Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    run_task_and_entry_result_callback(
                        |callback| open_or_create_entry_impl(&inner, &key, create, callback),
                        callback,
                    );
                }
            }));
            EntryResult::make_error(ERR_IO_PENDING)
        }
        State::Initialized => match state.backend.as_mut() {
            Some(backend) => {
                let priority = if create {
                    RequestPriority::Low
                } else {
                    RequestPriority::Highest
                };
                if create {
                    backend.create_entry(key.as_bytes(), priority, callback)
                } else {
                    backend.open_entry(key.as_bytes(), priority, callback)
                }
            }
            None => EntryResult::make_error(ERR_FAILED),
        },
        State::Failed => EntryResult::make_error(ERR_FAILED),
    }
}

/// `DoomEntry`, with the state of `inner`.
fn doom_entry_impl(inner: &Shared, key: &str, callback: CompletionOnceCallback) -> Error {
    let mut state = inner.borrow_mut();
    match state.state {
        State::BeforeInitialize | State::Initializing => {
            debug_assert_ne!(state.state, State::BeforeInitialize);
            let weak = Rc::downgrade(inner);
            let key = key.to_owned();
            state.pending_disk_cache_tasks.push(Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    run_task_and_callback(
                        |callback| doom_entry_impl(&inner, &key, callback),
                        callback,
                    );
                }
            }));
            ERR_IO_PENDING
        }
        State::Initialized => match state.backend.as_mut() {
            Some(backend) => backend.doom_entry(key.as_bytes(), RequestPriority::Low, callback),
            None => ERR_FAILED,
        },
        State::Failed => ERR_FAILED,
    }
}

/// `ClearAll`, with the state of `inner`.
fn clear_all_impl(inner: &Shared, callback: CompletionOnceCallback) -> Error {
    let mut state = inner.borrow_mut();
    match state.state {
        State::BeforeInitialize | State::Initializing => {
            debug_assert_ne!(state.state, State::BeforeInitialize);
            let weak = Rc::downgrade(inner);
            state.pending_disk_cache_tasks.push(Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    run_task_and_callback(|callback| clear_all_impl(&inner, callback), callback);
                }
            }));
            ERR_IO_PENDING
        }
        State::Initialized => match state.backend.as_mut() {
            Some(backend) => backend.doom_all_entries(callback),
            None => ERR_FAILED,
        },
        State::Failed => ERR_FAILED,
    }
}

/// `CreateIterator`, with the state of `inner`.
fn create_iterator_impl(inner: &Shared, callback: CreateIteratorCallback) {
    let iterator = {
        let mut state = inner.borrow_mut();
        match state.state {
            State::BeforeInitialize | State::Initializing => {
                debug_assert_ne!(state.state, State::BeforeInitialize);
                let weak = Rc::downgrade(inner);
                state.pending_disk_cache_tasks.push(Box::new(move || {
                    if let Some(inner) = weak.upgrade() {
                        create_iterator_impl(&inner, callback);
                    }
                }));
                return;
            }
            State::Initialized => state
                .backend
                .as_mut()
                .map(|backend| backend.create_iterator()),
            State::Failed => None,
        }
    };
    callback(iterator);
}

impl SharedDictionaryDiskCache {
    /// `SharedDictionaryDiskCache()`, with the default backend creation, which
    /// uses `env`.
    ///
    /// # Panics
    ///
    /// The default backend creation panics if the directory path is empty (the
    /// C++ `CHECK` in `CreateCacheBackend`).
    pub fn new(env: Rc<dyn DiskCacheEnv>) -> Self {
        let create: CreateBackendFn = Box::new(move |path, file_operations, callback| {
            assert!(
                !path.as_os_str().is_empty(),
                "the cache directory path must not be empty"
            );
            // The cache size is limited by the shared dictionary manager, so
            // `max_bytes` is the largest value. APP_CACHE avoids automatic
            // eviction.
            create_cache_backend(
                Rc::clone(&env),
                CacheBackendParams {
                    cache_type: CacheType::AppCache,
                    backend_type: BackendType::CacheBackendSimple,
                    file_operations,
                    path: path.to_path_buf(),
                    max_bytes: i64::MAX,
                    reset_handling: ResetHandling::ResetOnError,
                    net_log: None,
                    cache_encryption_delegate: None,
                },
                callback,
            )
        });
        Self::with_create_cache_backend(create)
    }

    /// A disk cache that creates its backend with `create_cache_backend`. This
    /// is how tests replace the backend.
    pub fn with_create_cache_backend(create_cache_backend: CreateBackendFn) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                state: State::BeforeInitialize,
                backend: None,
                pending_disk_cache_tasks: Vec::new(),
            })),
            create_cache_backend,
        }
    }

    /// `Initialize`: starts creating the backend in `cache_directory_path`.
    pub fn initialize(
        &self,
        cache_directory_path: &Path,
        file_operations_factory: Option<Rc<dyn BackendFileOperationsFactory>>,
    ) {
        {
            let mut inner = self.inner.borrow_mut();
            debug_assert_eq!(inner.state, State::BeforeInitialize);
            inner.state = State::Initializing;
        }
        let weak = Rc::downgrade(&self.inner);
        let result = (self.create_cache_backend)(
            cache_directory_path,
            file_operations_factory,
            Box::new(move |result| did_create_backend(&weak, result)),
        );
        if result.net_error != ERR_IO_PENDING {
            did_create_backend(&Rc::downgrade(&self.inner), result);
        }
    }

    /// `OpenOrCreateEntry`. If `create` is true, the entry is created if it
    /// does not exist.
    pub fn open_or_create_entry(
        &self,
        key: &str,
        create: bool,
        callback: EntryResultCallback,
    ) -> EntryResult {
        open_or_create_entry_impl(&self.inner, key, create, callback)
    }

    /// `GetWeakPtr`. The cache is held in an `Rc`, and this is a `Weak` of it.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `DoomEntry`.
    pub fn doom_entry(&self, key: &str, callback: CompletionOnceCallback) -> Error {
        doom_entry_impl(&self.inner, key, callback)
    }

    /// `ClearAll`.
    pub fn clear_all(&self, callback: CompletionOnceCallback) -> Error {
        clear_all_impl(&self.inner, callback)
    }

    /// `CreateIterator`. `callback` gets `None` if the backend failed.
    pub fn create_iterator(&self, callback: CreateIteratorCallback) {
        create_iterator_impl(&self.inner, callback);
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! The C++ tests use a real disk cache in a temporary directory. There is
    //! no working simple-cache backend in the tree, so these tests use a fake
    //! backend that has no entries. Tests that need stored entries, or a
    //! corrupted directory on disk, are not ported. See `lib.rs`.

    use super::*;
    use net_base_s2::net_error_list::{ERR_FAILED, OK};
    use net_http_s4::disk_cache::GetEntryCountCallback;

    /// A backend with no entries. Creating or opening an entry fails.
    struct FakeBackend;

    struct FakeIterator;

    impl BackendIterator for FakeIterator {
        fn open_next_entry(&mut self, _callback: EntryResultCallback) -> EntryResult {
            EntryResult::make_error(ERR_FAILED)
        }
    }

    impl Backend for FakeBackend {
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
            _key: &[u8],
            _priority: RequestPriority,
            _callback: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_FAILED)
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
            _initial_time: chromium_base::time::Time,
            _end_time: chromium_base::time::Time,
            _callback: CompletionOnceCallback,
        ) -> Error {
            OK
        }
        fn doom_entries_since(
            &mut self,
            _initial_time: chromium_base::time::Time,
            _callback: CompletionOnceCallback,
        ) -> Error {
            OK
        }
        fn calculate_size_of_all_entries(&mut self, _callback: Box<dyn FnOnce(i64)>) -> i64 {
            0
        }
        fn create_iterator(&mut self) -> Box<dyn BackendIterator> {
            Box::new(FakeIterator)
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

    fn backend_result(net_error: Error) -> BackendResult {
        if net_error == OK {
            BackendResult {
                net_error,
                backend: Some(Box::new(FakeBackend)),
            }
        } else {
            BackendResult::make_error(net_error)
        }
    }

    /// A creator that completes at once with `net_error`.
    fn sync_creator(net_error: Error) -> CreateBackendFn {
        Box::new(move |_, _, _| backend_result(net_error))
    }

    /// A creator that does not complete. The callback is kept in `slot`, so the
    /// test can finish the creation later.
    type Slot = Rc<RefCell<Option<BackendResultCallback>>>;

    fn deferred_creator(slot: Slot) -> CreateBackendFn {
        Box::new(move |_, _, callback| {
            *slot.borrow_mut() = Some(callback);
            BackendResult::make_error(ERR_IO_PENDING)
        })
    }

    fn finish_creation(slot: &Slot, net_error: Error) {
        let callback = slot.borrow_mut().take().expect("creation is pending");
        callback(backend_result(net_error));
    }

    fn new_cache(creator: CreateBackendFn) -> SharedDictionaryDiskCache {
        let cache = SharedDictionaryDiskCache::with_create_cache_backend(creator);
        cache.initialize(Path::new("dictionaries"), None);
        cache
    }

    /// Collects the value given to a completion callback.
    fn completion_recorder() -> (CompletionOnceCallback, Rc<RefCell<Option<Error>>>) {
        let result = Rc::new(RefCell::new(None));
        let recorded = Rc::clone(&result);
        (
            Box::new(move |error| *recorded.borrow_mut() = Some(error)),
            result,
        )
    }

    /// Collects the net error of an entry callback.
    fn entry_recorder() -> (EntryResultCallback, Rc<RefCell<Option<Error>>>) {
        let result = Rc::new(RefCell::new(None));
        let recorded = Rc::clone(&result);
        (
            Box::new(move |entry: EntryResult| *recorded.borrow_mut() = Some(entry.net_error())),
            result,
        )
    }

    #[test]
    fn open_nonexistent_entry_failure() {
        let cache = new_cache(sync_creator(OK));
        let (callback, _) = entry_recorder();
        let result = cache.open_or_create_entry("test", false, callback);
        assert_eq!(ERR_FAILED, result.net_error());
    }

    #[test]
    fn open_nonexistent_entry_failure_while_initializing() {
        let slot: Slot = Rc::new(RefCell::new(None));
        let cache = new_cache(deferred_creator(Rc::clone(&slot)));
        let (callback, recorded) = entry_recorder();
        let result = cache.open_or_create_entry("test", false, callback);
        assert_eq!(ERR_IO_PENDING, result.net_error());
        assert_eq!(None, *recorded.borrow());
        finish_creation(&slot, OK);
        assert_eq!(Some(ERR_FAILED), *recorded.borrow());
    }

    #[test]
    fn doom_entry() {
        let cache = new_cache(sync_creator(OK));
        let (callback, _) = completion_recorder();
        assert_eq!(OK, cache.doom_entry("test", callback));
    }

    #[test]
    fn doom_entry_while_initializing() {
        let slot: Slot = Rc::new(RefCell::new(None));
        let cache = new_cache(deferred_creator(Rc::clone(&slot)));
        let (callback, recorded) = completion_recorder();
        assert_eq!(ERR_IO_PENDING, cache.doom_entry("test", callback));
        assert_eq!(None, *recorded.borrow());
        finish_creation(&slot, OK);
        assert_eq!(Some(OK), *recorded.borrow());
    }

    #[test]
    fn doom_entry_corrupted_failure() {
        let cache = new_cache(sync_creator(ERR_FAILED));
        let (callback, _) = completion_recorder();
        assert_eq!(ERR_FAILED, cache.doom_entry("test", callback));
    }

    #[test]
    fn doom_entry_failure_while_initializing() {
        let slot: Slot = Rc::new(RefCell::new(None));
        let cache = new_cache(deferred_creator(Rc::clone(&slot)));
        let (callback, _) = completion_recorder();
        assert_eq!(ERR_IO_PENDING, cache.doom_entry("test", callback));
        let (callback, recorded) = completion_recorder();
        assert_eq!(ERR_IO_PENDING, cache.doom_entry("test", callback));
        finish_creation(&slot, ERR_FAILED);
        assert_eq!(Some(ERR_FAILED), *recorded.borrow());
    }

    #[test]
    fn clear_all() {
        let cache = new_cache(sync_creator(OK));
        let (callback, _) = completion_recorder();
        assert_eq!(OK, cache.clear_all(callback));
    }

    #[test]
    fn clear_all_while_initializing() {
        let slot: Slot = Rc::new(RefCell::new(None));
        let cache = new_cache(deferred_creator(Rc::clone(&slot)));
        let (callback, recorded) = completion_recorder();
        assert_eq!(ERR_IO_PENDING, cache.clear_all(callback));
        finish_creation(&slot, OK);
        assert_eq!(Some(OK), *recorded.borrow());
    }

    #[test]
    fn clear_all_corrupted_failure() {
        let cache = new_cache(sync_creator(ERR_FAILED));
        let (callback, _) = completion_recorder();
        assert_eq!(ERR_FAILED, cache.clear_all(callback));
    }

    #[test]
    fn create_iterator() {
        let cache = new_cache(sync_creator(OK));
        let iterator = Rc::new(RefCell::new(None));
        let recorded = Rc::clone(&iterator);
        cache.create_iterator(Box::new(move |it| {
            *recorded.borrow_mut() = Some(it.is_some())
        }));
        assert_eq!(Some(true), *iterator.borrow());
    }

    #[test]
    fn create_iterator_while_initializing() {
        let slot: Slot = Rc::new(RefCell::new(None));
        let cache = new_cache(deferred_creator(Rc::clone(&slot)));
        let called = Rc::new(RefCell::new(None));
        let recorded = Rc::clone(&called);
        cache.create_iterator(Box::new(move |it| {
            *recorded.borrow_mut() = Some(it.is_some());
        }));
        assert_eq!(None, *called.borrow());
        finish_creation(&slot, OK);
        assert_eq!(Some(true), *called.borrow());
    }

    #[test]
    fn create_iterator_corrupted_failure() {
        let cache = new_cache(sync_creator(ERR_FAILED));
        let called = Rc::new(RefCell::new(false));
        let recorded = Rc::clone(&called);
        cache.create_iterator(Box::new(move |it| {
            assert!(it.is_none());
            *recorded.borrow_mut() = true;
        }));
        assert!(*called.borrow());
    }

    #[test]
    fn create_iterator_corrupted_failure_while_initializing() {
        let slot: Slot = Rc::new(RefCell::new(None));
        let cache = new_cache(deferred_creator(Rc::clone(&slot)));
        let called = Rc::new(RefCell::new(false));
        let recorded = Rc::clone(&called);
        cache.create_iterator(Box::new(move |it| {
            assert!(it.is_none());
            *recorded.borrow_mut() = true;
        }));
        assert!(!*called.borrow());
        finish_creation(&slot, ERR_FAILED);
        assert!(*called.borrow());
    }

    #[test]
    fn pending_callbacks_are_dropped_with_the_cache() {
        let slot: Slot = Rc::new(RefCell::new(None));
        let cache = new_cache(deferred_creator(Rc::clone(&slot)));
        let (callback, recorded) = completion_recorder();
        assert_eq!(ERR_IO_PENDING, cache.doom_entry("test", callback));
        drop(cache);
        finish_creation(&slot, OK);
        assert_eq!(None, *recorded.borrow());
    }

    #[test]
    fn deleted_while_running_did_create_backend() {
        // The first callback deletes the cache. The second one must not run,
        // as the cache that queued it is gone.
        let slot: Slot = Rc::new(RefCell::new(None));
        let holder = Rc::new(RefCell::new(Some(new_cache(deferred_creator(Rc::clone(
            &slot,
        ))))));
        let first_holder = Rc::clone(&holder);
        let second_ran = Rc::new(RefCell::new(false));
        let second_flag = Rc::clone(&second_ran);
        {
            let cache = holder.borrow();
            let cache = cache.as_ref().expect("cache exists");
            assert_eq!(
                ERR_IO_PENDING,
                cache.doom_entry(
                    "test",
                    Box::new(move |_| {
                        first_holder.borrow_mut().take();
                    })
                )
            );
            assert_eq!(
                ERR_IO_PENDING,
                cache.doom_entry("test", Box::new(move |_| *second_flag.borrow_mut() = true))
            );
        }
        finish_creation(&slot, OK);
        assert!(holder.borrow().is_none());
        assert!(!*second_ran.borrow());
    }
}
