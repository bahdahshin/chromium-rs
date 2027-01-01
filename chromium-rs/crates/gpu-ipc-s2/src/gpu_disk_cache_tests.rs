// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `gpu_disk_cache`, in the order of `gpu_disk_cache_unittest.cc`.
//!
//! The disk cache backend is a fake that keeps its entries in memory. Every
//! callback of the fake runs later, as a task, so the tests run the pending
//! tasks where the C++ tests wait on a `RunLoop` or a `TestCompletionCallback`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use gpu_command_buffer_s14::gpu_disk_cache_type::{
    GpuDiskCacheHandle, GpuDiskCacheType, DISPLAY_COMPOSITOR_GPU_DISK_CACHE_HANDLE,
    GR_SHADER_GPU_DISK_CACHE_HANDLE,
};
use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::cache_type::{BackendType, CacheType};
use net_base_s4::io_buffer::IOBuffer;
use net_http_s4::disk_cache::{
    Backend, BackendIterator, BackendResult, BackendResultCallback, Entry, EntryResult,
    EntryResultCallback, RangeResult, ResetHandling,
};

use crate::gpu_disk_cache::{
    BlobLoadedForCacheCallback, GpuDiskCache, GpuDiskCacheEnv, GpuDiskCacheFactory, HandleToPathMap,
};

const CACHE_KEY: &[u8] = b"key";
const CACHE_VALUE: &[u8] = b"cached value";
const CACHE_KEY2: &[u8] = b"key2";
const CACHE_VALUE2: &[u8] = b"cached value2";

/// The key and blob pairs that a test has loaded.
type LoadedBlobs = Rc<RefCell<Vec<(Vec<u8>, Vec<u8>)>>>;

/// The state that the fake backends share.
#[derive(Default)]
struct World {
    /// Callbacks of the backend, run in order by `run_tasks`.
    tasks: VecDeque<Box<dyn FnOnce()>>,
    /// Tasks that the factory posts as best effort.
    background: Vec<Box<dyn FnOnce()>>,
    /// The blobs of the entries, by key. Index 1 of an entry is its blob.
    store: BTreeMap<Vec<u8>, Vec<u8>>,
    /// Each call to create a backend: (type, path, max bytes, reset handling).
    creations: Vec<(BackendType, PathBuf, i64, ResetHandling)>,
    /// When set, creating a backend fails with this error.
    fail_backend_with: Option<Error>,
}

/// Runs the backend and background tasks until none is left.
fn run_tasks(world: &Rc<RefCell<World>>) {
    loop {
        let task = {
            let mut world = world.borrow_mut();
            match world.tasks.pop_front() {
                Some(task) => Some(task),
                None => world.background.pop(),
            }
        };
        match task {
            Some(task) => task(),
            None => break,
        }
    }
}

struct FakeEnv {
    world: Rc<RefCell<World>>,
    command_line: CommandLine,
    features: FeatureList,
    histograms: Histograms,
}

impl FakeEnv {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            world: Rc::new(RefCell::new(World::default())),
            command_line: CommandLine::from_argv(["gpu-ipc-s2-test"]),
            features: FeatureList::default(),
            histograms: Histograms::default(),
        })
    }
}

impl GpuDiskCacheEnv for FakeEnv {
    fn command_line(&self) -> &CommandLine {
        &self.command_line
    }

    fn features(&self) -> &FeatureList {
        &self.features
    }

    fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    fn post_best_effort(&self, task: Box<dyn FnOnce()>) {
        self.world.borrow_mut().background.push(task);
    }

    fn create_cache_backend(
        &self,
        backend_type: BackendType,
        path: &Path,
        max_bytes: i64,
        reset_handling: ResetHandling,
        callback: BackendResultCallback,
    ) -> BackendResult {
        let mut world = self.world.borrow_mut();
        world
            .creations
            .push((backend_type, path.to_path_buf(), max_bytes, reset_handling));
        let task_world = Rc::clone(&self.world);
        match world.fail_backend_with {
            Some(error) => world
                .tasks
                .push_back(Box::new(move || callback(BackendResult::make_error(error)))),
            None => world.tasks.push_back(Box::new(move || {
                callback(BackendResult::make(Box::new(FakeBackend {
                    world: task_world,
                    max_bytes,
                })))
            })),
        }
        BackendResult::make_error(ERR_IO_PENDING)
    }
}

struct FakeBackend {
    world: Rc<RefCell<World>>,
    max_bytes: i64,
}

impl Backend for FakeBackend {
    fn get_cache_type(&self) -> CacheType {
        CacheType::ShaderCache
    }

    fn get_entry_count(
        &self,
        _callback: net_http_s4::disk_cache::GetEntryCountCallback,
    ) -> Result<i32, Error> {
        Ok(i32::try_from(self.world.borrow().store.len()).unwrap_or(i32::MAX))
    }

    fn open_or_create_entry(
        &mut self,
        key: &[u8],
        priority: RequestPriority,
        callback: EntryResultCallback,
    ) -> EntryResult {
        let result = self.open_entry(key, priority, Box::new(|_| {}));
        if result.net_error() == OK {
            return result;
        }
        self.create_entry(key, priority, callback)
    }

    fn open_entry(
        &mut self,
        key: &[u8],
        _priority: RequestPriority,
        _callback: EntryResultCallback,
    ) -> EntryResult {
        if self.world.borrow().store.contains_key(key) {
            EntryResult::make_opened(Box::new(FakeEntry {
                key: key.to_vec(),
                world: Rc::clone(&self.world),
            }))
        } else {
            EntryResult::make_error(ERR_FAILED)
        }
    }

    fn create_entry(
        &mut self,
        key: &[u8],
        _priority: RequestPriority,
        _callback: EntryResultCallback,
    ) -> EntryResult {
        let mut world = self.world.borrow_mut();
        if world.store.contains_key(key) {
            return EntryResult::make_error(ERR_FAILED);
        }
        world.store.insert(key.to_vec(), Vec::new());
        drop(world);
        EntryResult::make_created(Box::new(FakeEntry {
            key: key.to_vec(),
            world: Rc::clone(&self.world),
        }))
    }

    fn doom_entry(
        &mut self,
        key: &[u8],
        _priority: RequestPriority,
        _callback: CompletionOnceCallback,
    ) -> Error {
        self.world.borrow_mut().store.remove(key);
        OK
    }

    fn doom_all_entries(&mut self, callback: CompletionOnceCallback) -> Error {
        self.world.borrow_mut().store.clear();
        self.world
            .borrow_mut()
            .tasks
            .push_back(Box::new(move || callback(OK)));
        ERR_IO_PENDING
    }

    fn doom_entries_between(
        &mut self,
        _initial_time: Time,
        _end_time: Time,
        callback: CompletionOnceCallback,
    ) -> Error {
        self.doom_all_entries(callback)
    }

    fn doom_entries_since(
        &mut self,
        _initial_time: Time,
        callback: CompletionOnceCallback,
    ) -> Error {
        self.doom_all_entries(callback)
    }

    fn calculate_size_of_all_entries(&mut self, _callback: Box<dyn FnOnce(i64)>) -> i64 {
        let world = self.world.borrow();
        i64::try_from(world.store.values().map(Vec::len).sum::<usize>()).unwrap_or(i64::MAX)
    }

    fn create_iterator(&mut self) -> Box<dyn BackendIterator> {
        let keys = self.world.borrow().store.keys().cloned().collect();
        Box::new(FakeIterator {
            keys,
            world: Rc::clone(&self.world),
        })
    }

    fn get_stats(&mut self, _stats: &mut Vec<(Vec<u8>, Vec<u8>)>) {}

    fn on_external_cache_hit(&mut self, _key: &[u8]) {}

    fn max_file_size(&self) -> i64 {
        self.max_bytes
    }

    fn set_max_bytes(&mut self, max_bytes: i64) {
        self.max_bytes = max_bytes;
    }

    fn get_max_bytes_for_testing(&self) -> i64 {
        self.max_bytes
    }
}

struct FakeIterator {
    keys: VecDeque<Vec<u8>>,
    world: Rc<RefCell<World>>,
}

impl BackendIterator for FakeIterator {
    fn open_next_entry(&mut self, _callback: EntryResultCallback) -> EntryResult {
        while let Some(key) = self.keys.pop_front() {
            if self.world.borrow().store.contains_key(&key) {
                return EntryResult::make_opened(Box::new(FakeEntry {
                    key,
                    world: Rc::clone(&self.world),
                }));
            }
        }
        EntryResult::make_error(ERR_FAILED)
    }
}

struct FakeEntry {
    key: Vec<u8>,
    world: Rc<RefCell<World>>,
}

impl Entry for FakeEntry {
    fn doom(&mut self) {
        self.world.borrow_mut().store.remove(&self.key);
    }

    fn close(&mut self) {}

    fn get_key(&self) -> Vec<u8> {
        self.key.clone()
    }

    fn get_last_used(&self) -> Time {
        Time::default()
    }

    fn get_data_size(&self, index: i32) -> i64 {
        if index != 1 {
            return 0;
        }
        let world = self.world.borrow();
        i64::try_from(world.store.get(&self.key).map_or(0, Vec::len)).unwrap_or(i64::MAX)
    }

    fn read_data(
        &mut self,
        index: i32,
        _offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        if index != 1 {
            return ERR_FAILED;
        }
        let data = self
            .world
            .borrow()
            .store
            .get(&self.key)
            .cloned()
            .unwrap_or_default();
        let len = data.len().min(usize::try_from(buf_len).unwrap_or(0));
        let bytes = i32::try_from(len).unwrap_or(i32::MAX);
        self.world.borrow_mut().tasks.push_back(Box::new(move || {
            let filled = buf.fill(&data[..len]);
            callback(if filled { bytes } else { ERR_FAILED });
        }));
        ERR_IO_PENDING
    }

    fn write_data(
        &mut self,
        index: i32,
        _offset: i64,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        truncate: bool,
    ) -> i32 {
        if index != 1 {
            return ERR_FAILED;
        }
        let len = usize::try_from(buf_len).unwrap_or(0).min(buf.span().len());
        {
            let mut world = self.world.borrow_mut();
            let blob = world.store.entry(self.key.clone()).or_default();
            if truncate {
                blob.clear();
            }
            blob.extend_from_slice(&buf.span()[..len]);
        }
        self.world.borrow_mut().tasks.push_back(Box::new(move || {
            callback(i32::try_from(len).unwrap_or(i32::MAX))
        }));
        ERR_IO_PENDING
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
        _callback: net_http_s4::disk_cache::RangeResultCallback,
    ) -> RangeResult {
        RangeResult::from_error(ERR_FAILED)
    }

    fn could_be_sparse(&self) -> bool {
        false
    }

    fn cancel_sparse_io(&mut self) {}

    fn ready_for_sparse_io(&mut self, _callback: CompletionOnceCallback) -> Error {
        OK
    }

    fn set_last_used_time_for_test(&mut self, _time: Time) {}
}

/// A factory and the fake environment, and a unique path for each test.
struct Fixture {
    env: Rc<FakeEnv>,
    factory: Rc<GpuDiskCacheFactory>,
    path: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let env = FakeEnv::new();
        let factory = GpuDiskCacheFactory::new(
            Rc::clone(&env) as Rc<dyn GpuDiskCacheEnv>,
            &HandleToPathMap::new(),
        );
        Self {
            env,
            factory,
            path: PathBuf::from(format!("/fake-gpu-cache/{name}/cache")),
        }
    }

    fn world(&self) -> &Rc<RefCell<World>> {
        &self.env.world
    }

    /// `InitCache`: registers the cache path for the GlShaders type.
    fn init_cache(&self) -> GpuDiskCacheHandle {
        self.factory
            .get_cache_handle(GpuDiskCacheType::GlShaders, &self.path)
    }
}

/// Runs `call`, which gives a callback to the cache. Returns the result that the
/// call gives now, or, when it is pending, the error that the callback gets.
fn await_result(
    world: &Rc<RefCell<World>>,
    call: impl FnOnce(CompletionOnceCallback) -> Error,
) -> Error {
    let slot = Rc::new(Cell::new(None));
    let sink = Rc::clone(&slot);
    let rv = call(Box::new(move |rv| sink.set(Some(rv))));
    if rv != ERR_IO_PENDING {
        return rv;
    }
    run_tasks(world);
    slot.get().unwrap_or(ERR_FAILED)
}

/// `GetCacheSize`: the number of entries in the cache.
fn cache_size(world: &Rc<RefCell<World>>, cache: &Rc<GpuDiskCache>) -> i32 {
    let slot = Rc::new(Cell::new(None));
    let sink = Rc::clone(&slot);
    match cache.size(Box::new(move |count| sink.set(Some(count)))) {
        Ok(count) => count,
        Err(rv) => {
            assert_eq!(rv, ERR_IO_PENDING);
            run_tasks(world);
            slot.get().unwrap_or(-1)
        }
    }
}

/// `CreateAndReleaseCache`: creates the cache of `handle` and waits until it is
/// available.
fn create_and_release_cache(f: &Fixture, handle: &GpuDiskCacheHandle) {
    let cache = f
        .factory
        .create(handle, None, None, ResetHandling::ResetOnError);
    assert!(cache.is_some());
    let Some(cache) = cache else { return };
    assert_eq!(
        OK,
        await_result(f.world(), |cb| cache.set_available_callback(cb))
    );
}

/// Waits until the cache of `handle` is available, and returns it.
fn create_available(f: &Fixture, handle: &GpuDiskCacheHandle) -> Rc<GpuDiskCache> {
    let cache = f
        .factory
        .create(handle, None, None, ResetHandling::ResetOnError);
    let Some(cache) = cache else {
        panic!("the handle must have a path");
    };
    assert_eq!(
        OK,
        await_result(f.world(), |cb| cache.set_available_callback(cb))
    );
    cache
}

/// `base::Time::Max()`. `chromium_base::time` has no maximum time, so the last
/// second of year 9999 stands for it. The fake backend ignores the end time.
fn time_max() -> Time {
    Time::from_time_t(253_402_300_799)
}

/// A unique, empty directory under the system temporary directory, for one
/// test. `name` must be unique for each test.
fn unique_temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gpu-ipc-s2-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn clears_cache() {
    let f = Fixture::new("clears_cache");
    let handle = f.init_cache();
    let cache = create_available(&f, &handle);
    assert_eq!(0, cache_size(f.world(), &cache));
    cache.cache(CACHE_KEY, CACHE_VALUE);
    assert_eq!(
        OK,
        await_result(f.world(), |cb| cache.set_cache_complete_callback(cb))
    );
    assert_eq!(1, cache_size(f.world(), &cache));
    let time = Time::default();
    assert_eq!(
        OK,
        await_result(f.world(), |cb| cache.clear(time, time, cb))
    );
    assert_eq!(0, cache_size(f.world(), &cache));
}

#[test]
fn clear_by_path_triggers_callback() {
    let f = Fixture::new("clear_by_path_triggers_callback");
    let handle = f.init_cache();
    let cache = f
        .factory
        .create(&handle, None, None, ResetHandling::ResetOnError);
    if let Some(cache) = cache {
        cache.cache(CACHE_KEY, CACHE_VALUE);
    }
    let done = Rc::new(Cell::new(false));
    let sink = Rc::clone(&done);
    f.factory.clear_by_path(
        &f.path,
        Time::default(),
        time_max(),
        Box::new(move || sink.set(true)),
    );
    run_tasks(f.world());
    assert!(done.get());
}

#[test]
fn clear_by_path_with_empty_path_triggers_callback() {
    let f = Fixture::new("clear_by_path_with_empty_path");
    let done = Rc::new(Cell::new(false));
    let sink = Rc::clone(&done);
    f.factory.clear_by_path(
        Path::new(""),
        Time::default(),
        time_max(),
        Box::new(move || sink.set(true)),
    );
    assert!(done.get());
}

#[test]
fn clear_by_path_with_no_existing_cache() {
    let f = Fixture::new("clear_by_path_with_no_existing_cache");
    let done = Rc::new(Cell::new(false));
    let sink = Rc::clone(&done);
    f.factory.clear_by_path(
        &f.path,
        Time::default(),
        time_max(),
        Box::new(move || sink.set(true)),
    );
    assert!(done.get());
    // No cache was created for the path, so no backend was asked for.
    assert!(f.world().borrow().creations.is_empty());
}

/// For https://crbug.com/663589.
#[test]
fn safe_to_delete_cache_mid_entry_open() {
    let f = Fixture::new("safe_to_delete_cache_mid_entry_open");
    let handle = f.init_cache();
    // Create a cache and wait for it to open.
    let cache = create_available(&f, &handle);
    assert_eq!(0, cache_size(f.world(), &cache));
    // Start writing an entry, and delete the cache before the entry is written.
    cache.cache(CACHE_KEY, CACHE_VALUE);
    drop(cache);
    // Open a new cache and verify that all is well.
    let _cache = create_available(&f, &handle);
}

#[test]
fn multiple_loader_callbacks() {
    let f = Fixture::new("multiple_loader_callbacks");
    let handle = f.init_cache();
    let cache = create_available(&f, &handle);
    assert_eq!(0, cache_size(f.world(), &cache));
    // Write two entries, and wait for them to complete.
    let count = 2;
    cache.cache(CACHE_KEY, CACHE_VALUE);
    cache.cache(CACHE_KEY2, CACHE_VALUE2);
    assert_eq!(
        OK,
        await_result(f.world(), |cb| cache.set_cache_complete_callback(cb))
    );
    assert_eq!(count, cache_size(f.world(), &cache));
    // Close, re-open, and verify that two entries were loaded.
    drop(cache);
    let loaded_calls = Rc::new(Cell::new(0));
    let counter = Rc::clone(&loaded_calls);
    let loaded: BlobLoadedForCacheCallback = Rc::new(move |_handle, _key, _value| {
        counter.set(counter.get() + 1);
    });
    let cache = f
        .factory
        .create(&handle, Some(loaded), None, ResetHandling::ResetOnError);
    let Some(cache) = cache else {
        panic!("the cache must be created");
    };
    assert_eq!(
        OK,
        await_result(f.world(), |cb| cache.set_available_callback(cb))
    );
    assert_eq!(count, loaded_calls.get());
}

#[test]
fn modify_existing_key() {
    let f = Fixture::new("modify_existing_key");
    let handle = f.init_cache();
    let cache = create_available(&f, &handle);
    assert_eq!(0, cache_size(f.world(), &cache));
    cache.cache(CACHE_KEY, CACHE_VALUE2);
    assert_eq!(
        OK,
        await_result(f.world(), |cb| cache.set_cache_complete_callback(cb))
    );
    assert_eq!(1, cache_size(f.world(), &cache));
    // Cache a different value to the same key. The new value should be smaller
    // than old value to ensure the old value is fully removed from cache.
    cache.cache(CACHE_KEY, CACHE_VALUE);
    assert!(CACHE_KEY.len() < CACHE_KEY2.len());
    assert_eq!(
        OK,
        await_result(f.world(), |cb| cache.set_cache_complete_callback(cb))
    );
    assert_eq!(1, cache_size(f.world(), &cache));
    // Close, re-open, and verify that the second Cache() modified the value.
    drop(cache);
    let loaded_data: LoadedBlobs = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&loaded_data);
    let loaded: BlobLoadedForCacheCallback = Rc::new(move |_handle, key, value| {
        sink.borrow_mut().push((key.to_vec(), value.to_vec()));
    });
    let cache = f
        .factory
        .create(&handle, Some(loaded), None, ResetHandling::ResetOnError);
    let Some(cache) = cache else {
        panic!("the cache must be created");
    };
    assert_eq!(
        OK,
        await_result(f.world(), |cb| cache.set_available_callback(cb))
    );
    assert_eq!(
        vec![(CACHE_KEY.to_vec(), CACHE_VALUE.to_vec())],
        *loaded_data.borrow()
    );
}

#[test]
fn released_cache_handle() {
    // Init cache registers the handle.
    let f = Fixture::new("released_cache_handle");
    let handle = f.init_cache();
    {
        // Create a cache and use it to remove the handle.
        let cache = f
            .factory
            .create(&handle, None, None, ResetHandling::ResetOnError);
        let Some(cache) = cache else {
            panic!("the cache must be created");
        };
        f.factory.release_cache_handle(&cache);
    }
    // It should no longer be possible to get or create a cache using the handle.
    assert!(f
        .factory
        .create(&handle, None, None, ResetHandling::ResetOnError)
        .is_none());
    assert!(f.factory.get(&handle).is_none());
}

#[test]
fn destroyed_callback_called_one_instance() {
    let f = Fixture::new("destroyed_callback_called_one_instance");
    let handle = f.init_cache();
    // Create a cache with a destroy callback set.
    let destroyed = Rc::new(Cell::new(false));
    let sink = Rc::clone(&destroyed);
    let cache = f.factory.create(
        &handle,
        None,
        Some(Box::new(move |_handle| sink.set(true))),
        ResetHandling::ResetOnError,
    );
    assert!(cache.is_some());
    drop(cache);
    // Destroying the last and only reference to the cache runs the callback once
    // the backend's pending work has finished.
    run_tasks(f.world());
    assert!(destroyed.get());
}

#[test]
fn destroyed_callback_called_multiple_instance() {
    let f = Fixture::new("destroyed_callback_called_multiple_instance");
    let handle = f.init_cache();
    // Create a cache with a destroy callback set.
    let destroyed = Rc::new(Cell::new(false));
    let sink = Rc::clone(&destroyed);
    let cache_1 = f.factory.create(
        &handle,
        None,
        Some(Box::new(move |_handle| sink.set(true))),
        ResetHandling::ResetOnError,
    );
    let Some(cache_1) = cache_1 else {
        panic!("the cache must be created");
    };
    // Get another instance of the same cache.
    let cache_2 = f.factory.get(&handle);
    assert!(cache_2
        .as_ref()
        .is_some_and(|cache| Rc::ptr_eq(cache, &cache_1)));
    // Destroying one of the references should not trigger the callback.
    drop(cache_1);
    assert!(!destroyed.get());
    // Destroying the last reference triggers the callback.
    drop(cache_2);
    run_tasks(f.world());
    assert!(destroyed.get());
}

/// Verifies that ClearByCache completes even when the disk cache backend fails
/// to initialize.
#[test]
fn clear_by_cache_completes_when_cache_creation_fails() {
    let f = Fixture::new("clear_by_cache_completes_when_cache_creation_fails");
    f.world().borrow_mut().fail_backend_with = Some(ERR_FAILED);
    let handle = f.init_cache();
    let cache = f
        .factory
        .create(&handle, None, None, ResetHandling::NeverReset);
    assert!(cache.is_some());
    // The clear waits for the cache to become available. When the backend
    // creation fails, the pending callback completes the clear.
    let done = Rc::new(Cell::new(false));
    let sink = Rc::clone(&done);
    f.factory.clear_by_cache(
        cache,
        Time::default(),
        time_max(),
        Box::new(move || sink.set(true)),
    );
    run_tasks(f.world());
    assert!(done.get());
}

/// Verifies that SetAvailableCallback returns the error immediately when cache
/// creation has already failed.
#[test]
fn set_available_callback_returns_error_after_creation_failure() {
    let f = Fixture::new("set_available_callback_returns_error_after_creation_failure");
    f.world().borrow_mut().fail_backend_with = Some(ERR_FAILED);
    let handle = f.init_cache();
    let cache = f
        .factory
        .create(&handle, None, None, ResetHandling::NeverReset);
    let Some(cache) = cache else {
        panic!("the cache must be created");
    };
    // Wait for the async backend creation failure to arrive.
    let failed = Rc::new(Cell::new(None));
    let sink = Rc::clone(&failed);
    assert_eq!(
        ERR_IO_PENDING,
        cache.set_available_callback(Box::new(move |rv| sink.set(Some(rv))))
    );
    run_tasks(f.world());
    assert_eq!(Some(ERR_FAILED), failed.get());
    // SetAvailableCallback now returns the error immediately.
    let done = Rc::new(Cell::new(false));
    let sink = Rc::clone(&done);
    f.factory.clear_by_cache(
        Some(cache),
        Time::default(),
        time_max(),
        Box::new(move || sink.set(true)),
    );
    assert!(done.get());
}

#[test]
fn does_not_record_disk_size() {
    let mut f = Fixture::new("does_not_record_disk_size");
    // A real directory with 10 KB of files, as in the C++ test.
    let temp_dir = unique_temp_dir("does_not_record_disk_size");
    let gl_path = temp_dir.join("GPUCache");
    fs::create_dir_all(&gl_path).expect("create cache dir");
    fs::write(gl_path.join("data"), vec![b'x'; 10 * 1024]).expect("write data");
    f.path = gl_path;
    let handle = f
        .factory
        .get_cache_handle(GpuDiskCacheType::GlShaders, &f.path);
    create_and_release_cache(&f, &handle);
    run_tasks(f.world());
    // The sizes are only recorded on Windows.
    assert_eq!(
        0,
        f.env.histograms.total("GPU.ShaderCache.DiskSize.GlShaders")
    );
    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn reserved_handles_are_never_released() {
    let env = FakeEnv::new();
    let mut reserved = HandleToPathMap::new();
    reserved.insert(
        gpu_command_buffer_s14::gpu_disk_cache_type::GpuDiskCacheHandle::GlShader(
            DISPLAY_COMPOSITOR_GPU_DISK_CACHE_HANDLE,
        ),
        PathBuf::from("/fake-gpu-cache/reserved/ShaderCache"),
    );
    let factory = GpuDiskCacheFactory::new(Rc::clone(&env) as Rc<dyn GpuDiskCacheEnv>, &reserved);
    let handle = GpuDiskCacheHandle::GlShader(GR_SHADER_GPU_DISK_CACHE_HANDLE);
    assert!(factory.get(&handle).is_none());
    let cache = factory.create(
        &GpuDiskCacheHandle::GlShader(DISPLAY_COMPOSITOR_GPU_DISK_CACHE_HANDLE),
        None,
        None,
        ResetHandling::ResetOnError,
    );
    assert!(cache.is_some());
    let Some(cache) = cache else { return };
    // The pending backend creation holds the cache until it has run.
    run_tasks(&env.world);
    factory.release_cache_handle(&cache);
    drop(cache);
    run_tasks(&env.world);
    // The reserved handle is still registered.
    assert!(factory
        .create(
            &GpuDiskCacheHandle::GlShader(DISPLAY_COMPOSITOR_GPU_DISK_CACHE_HANDLE),
            None,
            None,
            ResetHandling::ResetOnError,
        )
        .is_some());
}
