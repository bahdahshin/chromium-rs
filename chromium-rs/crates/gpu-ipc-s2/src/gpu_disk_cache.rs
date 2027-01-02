// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/host/gpu_disk_cache.h` and `gpu_disk_cache.cc`.
//!
//! The C++ objects are reference counted, and their callbacks hold references
//! to them. Here `Rc` plays that part. A `GpuDiskCache` has interior mutability
//! because the factory, its entries and its helpers all point back to it. The
//! C++ raw pointers that point back are `Weak` references or plain `Rc` clones,
//! as noted on each field.
//!
//! Everything runs on one thread, as the C++ `THREAD_CHECKER`s require. The
//! disk cache backend, the command line, the feature list, the histograms and
//! the posting of the best effort task are taken as the `GpuDiskCacheEnv`
//! trait. The backend must run every callback later, never inside the call
//! that it came from; it may return a result at once instead, as the C++ does.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use gpu_command_buffer_s14::gpu_disk_cache_type::{
    get_handle_type, GpuDiskCacheGlShaderHandle, GpuDiskCacheHandle, GpuDiskCacheType,
    DISPLAY_COMPOSITOR_GPU_DISK_CACHE_HANDLE, GRAPHITE_DAWN_GPU_DISK_CACHE_HANDLE,
    GR_SHADER_GPU_DISK_CACHE_HANDLE,
};
use gpu_config_s1::gpu_preferences::get_default_gpu_disk_cache_size;
use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::features::{
    DiskCacheBackend, SHADER_DISK_CACHE_BACKEND_EXPERIMENT, SHADER_DISK_CACHE_BACKEND_TYPE,
};
use net_base_s4::cache_type::BackendType;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, StringIOBuffer};
use net_http_s4::disk_cache::{
    Backend, BackendIterator, BackendResult, BackendResultCallback, Entry, EntryResult,
    EntryResultCallback, ResetHandling,
};

use crate::shader_cache_metrics::{record_shader_cache_disk_size, RECORD_SHADER_CACHE_DISK_SIZE};

/// `kCacheIndex`: the stream of an entry that holds the blob.
const CACHE_INDEX: i32 = 1;

/// `base::RepeatingCallback<void(const std::string&, const std::string&)>`: a
/// key and a blob that were read from the disk.
pub type BlobLoadedCallback = Rc<dyn Fn(&[u8], &[u8])>;

/// `GpuDiskCacheFactory::BlobLoadedForCacheCallback`: the handle, the key and
/// the blob.
pub type BlobLoadedForCacheCallback = Rc<dyn Fn(&GpuDiskCacheHandle, &[u8], &[u8])>;

/// `GpuDiskCacheFactory::CacheDestroyedCallback`: receives the handle.
pub type CacheDestroyedCallback = Box<dyn FnOnce(&GpuDiskCacheHandle)>;

/// `GpuDiskCacheFactory::HandleToPathMap`.
pub type HandleToPathMap = HashMap<GpuDiskCacheHandle, PathBuf>;

/// `GpuDiskCache::SizeCallback`: receives the entry count.
pub type SizeCallback = Box<dyn FnOnce(i32)>;

/// The C++ globals and services that the caches use, which the caller supplies.
pub trait GpuDiskCacheEnv {
    /// `base::CommandLine::ForCurrentProcess()`, used for the default size.
    fn command_line(&self) -> &CommandLine;

    /// `base::FeatureList`, the global feature state.
    fn features(&self) -> &FeatureList;

    /// The histograms that the cache sizes are recorded to.
    fn histograms(&self) -> &Histograms;

    /// Runs `task` later, as `base::ThreadPool::PostTask` with
    /// `BEST_EFFORT`. The task runs on the sequence of the caller, not on a
    /// pool thread, because its histograms are not `Send`.
    fn post_best_effort(&self, task: Box<dyn FnOnce()>);

    /// `disk_cache::CreateCacheBackend` for `net::SHADER_CACHE`, with no file
    /// operations, no net log and no encryption delegate. The callback gets the
    /// result later, and the returned value is the result that is known now.
    fn create_cache_backend(
        &self,
        backend_type: BackendType,
        path: &Path,
        max_bytes: i64,
        reset_handling: ResetHandling,
        callback: BackendResultCallback,
    ) -> BackendResult;
}

/// `gpu::GetCacheNameForMetrics` (in C++ an anonymous function): the name of
/// the cache in the `GPU.ShaderCache.DiskSize` histogram.
fn get_cache_name_for_metrics(handle: &GpuDiskCacheHandle) -> &'static str {
    if *handle == GpuDiskCacheHandle::GlShader(DISPLAY_COMPOSITOR_GPU_DISK_CACHE_HANDLE) {
        return "DisplayCompositor";
    }
    if *handle == GpuDiskCacheHandle::GlShader(GR_SHADER_GPU_DISK_CACHE_HANDLE) {
        return "GrShader";
    }
    if *handle == GpuDiskCacheHandle::DawnGraphite(GRAPHITE_DAWN_GPU_DISK_CACHE_HANDLE) {
        return "GraphiteDawn";
    }
    match get_handle_type(handle) {
        GpuDiskCacheType::GlShaders => "GlShaders",
        GpuDiskCacheType::DawnWebGPU => "DawnWebGPU",
        GpuDiskCacheType::DawnGraphite => "DawnGraphite",
    }
}

/// The identity of a cache, as the C++ raw pointer `GpuDiskCache*` is used as a
/// map key.
fn cache_key(cache: &GpuDiskCache) -> usize {
    std::ptr::from_ref(cache) as usize
}

/// Whether a cache is ready to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CacheAvailability {
    Initializing,
    Available,
    Failed,
}

/// The state of a `GpuDiskCache` that is not the backend.
struct CacheState {
    cache_state: CacheAvailability,
    is_initialized: bool,
    available_callback: Option<CompletionOnceCallback>,
    cache_complete_callback: Option<CompletionOnceCallback>,
    blob_loaded_cb: BlobLoadedCallback,
    cache_destroyed_cb: Option<Box<dyn FnOnce()>>,
}

/// `GpuDiskCache`: the interface to the on disk cache for the GPU process.
pub struct GpuDiskCache {
    /// `factory_`. A `Weak`, because the factory owns the handles and the map
    /// of caches.
    factory: Weak<GpuDiskCacheFactory>,
    env: Rc<dyn GpuDiskCacheEnv>,
    cache_path: PathBuf,
    state: RefCell<CacheState>,
    /// `backend_`.
    backend: RefCell<Option<Box<dyn Backend>>>,
    /// `helper_`. It owns the helper while it reads, and the helper holds the
    /// cache, so the pair is released when the read completes.
    helper: RefCell<Option<Rc<RefCell<GpuDiskCacheReadHelper>>>>,
    /// `entries_`, by a number that is never reused. The entries hold the
    /// cache, so an entry is released when it completes.
    entries: RefCell<HashMap<u64, Rc<RefCell<GpuDiskCacheEntry>>>>,
    next_entry_id: Cell<u64>,
}

impl GpuDiskCache {
    /// `GpuDiskCache::GpuDiskCache`: registers the cache with the factory.
    fn new(
        factory: &Rc<GpuDiskCacheFactory>,
        cache_path: PathBuf,
        blob_loaded_cb: BlobLoadedCallback,
        cache_destroyed_cb: Option<Box<dyn FnOnce()>>,
    ) -> Rc<Self> {
        let cache = Rc::new(Self {
            factory: Rc::downgrade(factory),
            env: Rc::clone(&factory.env),
            cache_path: cache_path.clone(),
            state: RefCell::new(CacheState {
                cache_state: CacheAvailability::Initializing,
                is_initialized: false,
                available_callback: None,
                cache_complete_callback: None,
                blob_loaded_cb,
                cache_destroyed_cb,
            }),
            backend: RefCell::new(None),
            helper: RefCell::new(None),
            entries: RefCell::new(HashMap::new()),
            next_entry_id: Cell::new(0),
        });
        factory.add_to_cache(&cache_path, Rc::downgrade(&cache));
        cache
    }

    /// `GpuDiskCache::backend`: runs `f` on the backend, if there is one. The
    /// C++ returns a raw pointer, which is null before the backend exists.
    fn with_backend<R, F>(&self, f: F) -> Option<R>
    where
        F: for<'a> FnOnce(&'a mut (dyn Backend + 'a)) -> R,
    {
        let mut backend = self.backend.borrow_mut();
        let backend: &mut (dyn Backend + 'static) = backend.as_deref_mut()?;
        Some(f(backend))
    }

    /// `GpuDiskCache::Init`. The cache is created on the disk, and the callback
    /// is run when the backend is ready, or when its creation has failed.
    ///
    /// # Panics
    ///
    /// Panics if the cache is initialized twice, and if the environment
    /// returns `OK` at once, as the C++ `NOTREACHED`s do.
    fn init(self: &Rc<Self>, reset_handling: ResetHandling) {
        {
            let mut state = self.state.borrow_mut();
            assert!(!state.is_initialized, "GpuDiskCache initialized twice");
            state.is_initialized = true;
        }
        let features = self.env.features();
        let mut backend_type = BackendType::CacheBackendDefault;
        if features.is_enabled(&SHADER_DISK_CACHE_BACKEND_EXPERIMENT)
            && SHADER_DISK_CACHE_BACKEND_TYPE.get(features) == DiskCacheBackend::Simple
        {
            backend_type = BackendType::CacheBackendSimple;
        }
        let max_bytes = i64::try_from(get_default_gpu_disk_cache_size(
            self.env.command_line(),
            features,
        ))
        .unwrap_or(i64::MAX);
        let this = Rc::clone(self);
        let rv = self.env.create_cache_backend(
            backend_type,
            &self.cache_path,
            max_bytes,
            reset_handling,
            Box::new(move |result| this.cache_created(result)),
        );
        assert!(
            rv.net_error != OK,
            "a disk cache backend cannot be created at once"
        );
    }

    /// `GpuDiskCache::Cache`: stores `blob` under `key`. Does nothing unless the
    /// cache is available. A blob that is larger than `i32::MAX` bytes is not
    /// stored, since the disk cache sizes are `int`.
    pub fn cache(self: &Rc<Self>, key: &[u8], blob: &[u8]) {
        if self.state.borrow().cache_state != CacheAvailability::Available {
            return;
        }
        if i32::try_from(blob.len()).is_err() {
            return;
        }
        let id = self.next_entry_id.get();
        self.next_entry_id.set(id.wrapping_add(1));
        let entry = GpuDiskCacheEntry::new_shared(self, id, key.to_vec(), blob.to_vec());
        entry.borrow_mut().open_entry();
        // The entry is inserted after it starts, as in C++. An entry whose
        // operation completes at once therefore stays in the map (see lib.rs).
        self.entries.borrow_mut().insert(id, entry);
    }

    /// `GpuDiskCache::Clear`. A null `begin_time` dooms all entries. Returns
    /// `ERR_FAILED` and drops `callback` when there is no backend.
    pub fn clear(
        &self,
        begin_time: Time,
        end_time: Time,
        callback: CompletionOnceCallback,
    ) -> Error {
        self.with_backend(|backend| {
            if begin_time.is_null() {
                backend.doom_all_entries(callback)
            } else {
                backend.doom_entries_between(begin_time, end_time, callback)
            }
        })
        .unwrap_or(ERR_FAILED)
    }

    /// `GpuDiskCache::Size`. Returns the count, or `ERR_IO_PENDING` when the
    /// count comes later through `callback`.
    pub fn size(&self, callback: SizeCallback) -> Result<i32, Error> {
        if self.state.borrow().cache_state != CacheAvailability::Available {
            return Err(ERR_FAILED);
        }
        self.with_backend(|backend| backend.get_entry_count(callback))
            .unwrap_or(Err(ERR_FAILED))
    }

    /// `GpuDiskCache::SetAvailableCallback`.
    pub fn set_available_callback(&self, callback: CompletionOnceCallback) -> Error {
        let mut state = self.state.borrow_mut();
        if state.cache_state == CacheAvailability::Available {
            return OK;
        }
        if state.cache_state == CacheAvailability::Failed {
            return ERR_FAILED;
        }
        state.available_callback = Some(callback);
        ERR_IO_PENDING
    }

    /// `GpuDiskCache::CacheCreatedCallback`.
    fn cache_created(self: &Rc<Self>, result: BackendResult) {
        if result.net_error != OK {
            let available = {
                let mut state = self.state.borrow_mut();
                state.cache_state = CacheAvailability::Failed;
                state.available_callback.take()
            };
            if let Some(callback) = available {
                callback(result.net_error);
            }
            return;
        }
        *self.backend.borrow_mut() = result.backend;
        let blob_loaded_cb = Rc::clone(&self.state.borrow().blob_loaded_cb);
        let helper = GpuDiskCacheReadHelper::new_shared(self, blob_loaded_cb);
        *self.helper.borrow_mut() = Some(Rc::clone(&helper));
        helper.borrow_mut().load_cache();
    }

    /// `GpuDiskCache::EntryComplete`: removes the entry. When the last entry is
    /// gone, the callback for the complete cache runs.
    fn entry_complete(&self, id: u64) {
        let removed = self.entries.borrow_mut().remove(&id);
        drop(removed);
        let callback = if self.entries.borrow().is_empty() {
            self.state.borrow_mut().cache_complete_callback.take()
        } else {
            None
        };
        if let Some(callback) = callback {
            callback(OK);
        }
    }

    /// `GpuDiskCache::ReadComplete`: the cache is available after the old
    /// values have been read from the disk.
    fn read_complete(&self) {
        // Dropping the helper here is safe: the helper that calls this is kept
        // alive by its caller.
        let helper = self.helper.borrow_mut().take();
        drop(helper);
        let available = {
            let mut state = self.state.borrow_mut();
            state.cache_state = CacheAvailability::Available;
            state.available_callback.take()
        };
        if let Some(callback) = available {
            callback(OK);
        }
    }

    /// `GpuDiskCache::SetCacheCompleteCallback`. Returns `OK` and drops the
    /// callback when there are no entries, as the C++ does.
    pub fn set_cache_complete_callback(&self, callback: CompletionOnceCallback) -> Error {
        if self.entries.borrow().is_empty() {
            return OK;
        }
        self.state.borrow_mut().cache_complete_callback = Some(callback);
        ERR_IO_PENDING
    }
}

impl Drop for GpuDiskCache {
    /// `GpuDiskCache::~GpuDiskCache`. The factory forgets the cache first, and
    /// then the destroyed callback runs.
    ///
    /// # Panics
    ///
    /// Panics if the available callback is still pending, as the C++ `CHECK`.
    fn drop(&mut self) {
        let state = self.state.get_mut();
        assert!(
            state.available_callback.is_none(),
            "GpuDiskCache destroyed with a pending available_callback"
        );
        if let Some(factory) = self.factory.upgrade() {
            factory.remove_from_cache(&self.cache_path);
        }
        if let Some(callback) = state.cache_destroyed_cb.take() {
            callback();
        }
    }
}

/// `GpuDiskCacheEntry`: stores or updates one blob in the cache. Its disk
/// entry is closed when it is dropped, as the C++ destructor does.
struct GpuDiskCacheEntry {
    id: u64,
    /// `cache_`. Weak, as the C++ raw pointer: the cache owns its entries, and
    /// destroying it abandons the operations.
    cache: Weak<GpuDiskCache>,
    weak_self: Weak<RefCell<GpuDiskCacheEntry>>,
    op_type: EntryOp,
    key: Vec<u8>,
    blob: Vec<u8>,
    entry: Option<Box<dyn Entry>>,
    /// Set when the entry has left the cache. The C++ erases the object, and
    /// its operation loop then stops.
    completed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryOp {
    OpenEntry,
    WriteData,
    CreateEntry,
    ReopenEntry,
}

impl GpuDiskCacheEntry {
    fn new_shared(
        cache: &Rc<GpuDiskCache>,
        id: u64,
        key: Vec<u8>,
        blob: Vec<u8>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                id,
                cache: Rc::downgrade(cache),
                weak_self: weak.clone(),
                op_type: EntryOp::OpenEntry,
                key,
                blob,
                entry: None,
                completed: false,
            })
        })
    }

    /// `cache_->backend()`: runs `f` on the backend, if the cache and its
    /// backend still exist.
    fn with_backend<R>(&self, f: impl FnOnce(&mut dyn Backend) -> R) -> Option<R> {
        let cache = self.cache.upgrade()?;
        cache.with_backend(f)
    }

    /// A callback for the backend that runs `f` on the entry, if it still exists.
    fn callback<F>(&self, f: F) -> impl FnOnce(EntryResult) + 'static
    where
        F: Fn(&mut GpuDiskCacheEntry, EntryResult) + 'static,
    {
        let weak = self.weak_self.clone();
        move |result| {
            if let Some(entry) = weak.upgrade() {
                f(&mut entry.borrow_mut(), result);
            }
        }
    }

    /// `GpuDiskCacheEntry::Cache` (which calls `OpenEntry`). Without a backend
    /// the operation fails with `ERR_FAILED`.
    fn open_entry(&mut self) -> Error {
        let weak = self.weak_self.clone();
        let callback: EntryResultCallback = Box::new(move |result| {
            if let Some(entry) = weak.upgrade() {
                entry.borrow_mut().on_entry_open_complete(result);
            }
        });
        let key = self.key.clone();
        let result = self
            .with_backend(|backend| backend.open_entry(&key, RequestPriority::Highest, callback))
            .unwrap_or_else(|| EntryResult::make_error(ERR_FAILED));
        let rv = result.net_error();
        if rv != ERR_IO_PENDING {
            self.on_entry_open_complete(result);
        }
        rv
    }

    /// `GpuDiskCacheEntry::OnOpComplete`: runs the steps of the operation,
    /// until one of them waits for the disk or the entry has left the cache.
    fn on_op_complete(&mut self, mut rv: Error) {
        loop {
            rv = match self.op_type {
                EntryOp::OpenEntry => self.open_callback(rv),
                EntryOp::CreateEntry => self.write_callback(rv),
                EntryOp::WriteData => self.io_complete(rv),
                EntryOp::ReopenEntry => self.reopen_callback(rv),
            };
            if rv == ERR_IO_PENDING || self.completed {
                break;
            }
        }
    }

    /// `GpuDiskCacheEntry::OnEntryOpenComplete`.
    fn on_entry_open_complete(&mut self, mut result: EntryResult) {
        let rv = result.net_error();
        self.entry = result.release_entry();
        self.on_op_complete(rv);
    }

    /// `GpuDiskCacheEntry::OpenCallback`.
    fn open_callback(&mut self, rv: Error) -> Error {
        if rv == OK {
            // A size that does not fit in a length cannot match the blob, so
            // the blob is written again.
            let existing_size = self
                .entry
                .as_ref()
                .and_then(|entry| usize::try_from(entry.get_data_size(CACHE_INDEX)).ok());
            if existing_size != Some(self.blob.len()) {
                // The blob has changed.
                return self.write_callback(OK);
            }
            // The blob is unchanged.
            let key = self.key.clone();
            self.with_backend(|backend| backend.on_external_cache_hit(&key));
            self.complete();
            return rv;
        }
        self.op_type = EntryOp::CreateEntry;
        let callback = self.callback(|entry, result| entry.on_entry_open_complete(result));
        let key = self.key.clone();
        let create = self
            .with_backend(|backend| {
                backend.create_entry(&key, RequestPriority::Highest, Box::new(callback))
            })
            .unwrap_or_else(|| EntryResult::make_error(ERR_FAILED));
        let rv = create.net_error();
        let mut create = create;
        if rv != ERR_IO_PENDING {
            self.entry = create.release_entry(); // may be None
        }
        rv
    }

    /// `GpuDiskCacheEntry::ReopenCallback`.
    fn reopen_callback(&mut self, rv: Error) -> Error {
        if rv == OK {
            let key = self.key.clone();
            self.with_backend(|backend| backend.on_external_cache_hit(&key));
        }
        self.complete();
        rv
    }

    /// `GpuDiskCacheEntry::WriteCallback`.
    fn write_callback(&mut self, rv: Error) -> Error {
        if rv != OK {
            // The entry may have been created by another write to the same key
            // in the meantime. Opening it again tells.
            if rv == ERR_FAILED {
                self.op_type = EntryOp::ReopenEntry;
                return self.open_entry();
            }
            self.complete();
            return rv;
        }
        self.op_type = EntryOp::WriteData;
        let weak = self.weak_self.clone();
        let callback = Box::new(move |rv: Error| {
            if let Some(entry) = weak.upgrade() {
                entry.borrow_mut().on_op_complete(rv);
            }
        });
        let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(self.blob.clone()));
        let length = i32::try_from(self.blob.len()).unwrap_or(i32::MAX);
        match self.entry.as_mut() {
            Some(entry) => entry.write_data(CACHE_INDEX, 0, buffer, length, callback, true),
            None => ERR_FAILED,
        }
    }

    /// `GpuDiskCacheEntry::IOComplete`.
    fn io_complete(&mut self, rv: Error) -> Error {
        self.complete();
        rv
    }

    /// `EntryComplete(this)`. Removes the entry from the cache, which ends the
    /// operation loop.
    fn complete(&mut self) {
        self.completed = true;
        if let Some(cache) = self.cache.upgrade() {
            cache.entry_complete(self.id);
        }
    }
}

impl Drop for GpuDiskCacheEntry {
    /// `~GpuDiskCacheEntry`.
    fn drop(&mut self) {
        if let Some(mut entry) = self.entry.take() {
            entry.close();
        }
    }
}

/// `GpuDiskCacheReadHelper`: loads all of the cached blobs from the disk cache
/// and passes them to the memory cache.
struct GpuDiskCacheReadHelper {
    /// `cache_`. Weak, as in C++: the cache owns this helper.
    cache: Weak<GpuDiskCache>,
    weak_self: Weak<RefCell<GpuDiskCacheReadHelper>>,
    blob_loaded_callback: BlobLoadedCallback,
    op_type: ReadOp,
    iter: Option<Box<dyn BackendIterator>>,
    buf: Option<Rc<FillOnceIOBuffer>>,
    entry: Option<Box<dyn Entry>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadOp {
    Terminate,
    OpenNext,
    OpenNextComplete,
    ReadComplete,
    IterationFinished,
}

impl GpuDiskCacheReadHelper {
    fn new_shared(
        cache: &Rc<GpuDiskCache>,
        blob_loaded_callback: BlobLoadedCallback,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                cache: Rc::downgrade(cache),
                weak_self: weak.clone(),
                blob_loaded_callback,
                op_type: ReadOp::OpenNext,
                iter: None,
                buf: None,
                entry: None,
            })
        })
    }

    /// `GpuDiskCacheReadHelper::LoadCache`.
    fn load_cache(&mut self) {
        self.on_op_complete(OK);
    }

    /// `GpuDiskCacheReadHelper::OnOpComplete`.
    fn on_op_complete(&mut self, mut rv: Error) {
        loop {
            rv = match self.op_type {
                ReadOp::OpenNext => self.open_next_entry(),
                ReadOp::OpenNextComplete => self.open_next_entry_complete(rv),
                ReadOp::ReadComplete => self.read_complete(rv),
                ReadOp::IterationFinished => self.iteration_complete(),
                ReadOp::Terminate => {
                    if let Some(cache) = self.cache.upgrade() {
                        cache.read_complete();
                    }
                    ERR_IO_PENDING // breaks the loop
                }
            };
            if rv == ERR_IO_PENDING {
                break;
            }
        }
    }

    /// `GpuDiskCacheReadHelper::OnEntryOpenComplete`.
    fn on_entry_open_complete(&mut self, mut result: EntryResult) {
        let rv = result.net_error();
        self.entry = result.release_entry();
        self.on_op_complete(rv);
    }

    /// `GpuDiskCacheReadHelper::OpenNextEntry`.
    fn open_next_entry(&mut self) -> Error {
        self.op_type = ReadOp::OpenNextComplete;
        if self.iter.is_none() {
            self.iter = self
                .cache
                .upgrade()
                .and_then(|cache| cache.with_backend(|backend| backend.create_iterator()));
        }
        let weak = self.weak_self.clone();
        let callback: EntryResultCallback = Box::new(move |result| {
            if let Some(helper) = weak.upgrade() {
                helper.borrow_mut().on_entry_open_complete(result);
            }
        });
        let Some(iter) = self.iter.as_mut() else {
            // No backend, so there are no entries to read.
            self.op_type = ReadOp::IterationFinished;
            return OK;
        };
        let mut result = iter.open_next_entry(callback);
        let rv = result.net_error();
        if rv != ERR_IO_PENDING {
            self.entry = result.release_entry();
        }
        rv
    }

    /// `GpuDiskCacheReadHelper::OpenNextEntryComplete`.
    ///
    /// A negative error other than `ERR_FAILED` is returned as it is, and the
    /// operation stays in the same state, so `on_op_complete` calls this step
    /// again with the same error. See lib.rs.
    fn open_next_entry_complete(&mut self, rv: Error) -> Error {
        if rv == ERR_FAILED {
            self.iter = None;
            self.op_type = ReadOp::IterationFinished;
            return OK;
        }
        if rv < 0 {
            return rv;
        }
        self.op_type = ReadOp::ReadComplete;
        let size = self
            .entry
            .as_ref()
            .map(|entry| entry.get_data_size(CACHE_INDEX));
        let buffer_size = size
            .and_then(|size| usize::try_from(size).ok())
            .filter(|&size| net_base_s4::io_buffer::assert_valid_buffer_size(size));
        let Some(buffer_size) = buffer_size else {
            // A size that is not a valid buffer size: the entry is closed and
            // left out of the read, and the iteration goes on.
            if let Some(mut entry) = self.entry.take() {
                entry.close();
            }
            self.op_type = ReadOp::OpenNext;
            return OK;
        };
        let buf = Rc::new(FillOnceIOBuffer::new(buffer_size));
        self.buf = Some(Rc::clone(&buf));
        let length = buf.size();
        let weak = self.weak_self.clone();
        let callback = Box::new(move |rv: Error| {
            if let Some(helper) = weak.upgrade() {
                helper.borrow_mut().on_op_complete(rv);
            }
        });
        let shared: Rc<dyn IOBuffer> = buf;
        match self.entry.as_mut() {
            Some(entry) => entry.read_data(CACHE_INDEX, 0, shared, length, callback),
            None => ERR_FAILED,
        }
    }

    /// `GpuDiskCacheReadHelper::ReadComplete`.
    fn read_complete(&mut self, rv: Error) -> Error {
        if let Some(buf) = self.buf.as_ref() {
            if rv != 0 && rv == buf.size() {
                if let Some(entry) = self.entry.as_ref() {
                    let key = entry.get_key();
                    (self.blob_loaded_callback)(&key, buf.span());
                }
            }
        }
        self.buf = None;
        if let Some(mut entry) = self.entry.take() {
            entry.close();
        }
        self.op_type = ReadOp::OpenNext;
        OK
    }

    /// `GpuDiskCacheReadHelper::IterationComplete`.
    fn iteration_complete(&mut self) -> Error {
        self.iter = None;
        self.op_type = ReadOp::Terminate;
        OK
    }
}

impl Drop for GpuDiskCacheReadHelper {
    /// `~GpuDiskCacheReadHelper`.
    fn drop(&mut self) {
        if let Some(mut entry) = self.entry.take() {
            entry.close();
        }
        self.iter = None;
    }
}

/// `GpuDiskCacheClearHelper`: clears a range of one cache, after the cache is
/// available.
struct GpuDiskCacheClearHelper {
    factory: Weak<GpuDiskCacheFactory>,
    weak_self: Weak<RefCell<GpuDiskCacheClearHelper>>,
    cache: Rc<GpuDiskCache>,
    op_type: ClearOp,
    delete_begin: Time,
    delete_end: Time,
    callback: Option<Box<dyn FnOnce()>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClearOp {
    Terminate,
    VerifyCacheSetup,
    DeleteCache,
}

impl GpuDiskCacheClearHelper {
    fn new_shared(
        factory: &Rc<GpuDiskCacheFactory>,
        cache: Rc<GpuDiskCache>,
        delete_begin: Time,
        delete_end: Time,
        callback: Box<dyn FnOnce()>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                factory: Rc::downgrade(factory),
                weak_self: weak.clone(),
                cache,
                op_type: ClearOp::VerifyCacheSetup,
                delete_begin,
                delete_end,
                callback: Some(callback),
            })
        })
    }

    /// `GpuDiskCacheClearHelper::Clear`.
    fn clear(&mut self) {
        self.do_clear_gpu_cache(OK);
    }

    /// `GpuDiskCacheClearHelper::DoClearGpuCache`.
    fn do_clear_gpu_cache(&mut self, mut rv: Error) {
        while rv != ERR_IO_PENDING {
            match self.op_type {
                ClearOp::VerifyCacheSetup => {
                    let weak = self.weak_self.clone();
                    rv = self
                        .cache
                        .set_available_callback(Box::new(move |rv: Error| {
                            if let Some(helper) = weak.upgrade() {
                                helper.borrow_mut().do_clear_gpu_cache(rv);
                            }
                        }));
                    self.op_type = ClearOp::DeleteCache;
                }
                ClearOp::DeleteCache => {
                    if rv == OK {
                        let weak = self.weak_self.clone();
                        rv = self.cache.clear(
                            self.delete_begin,
                            self.delete_end,
                            Box::new(move |rv: Error| {
                                if let Some(helper) = weak.upgrade() {
                                    helper.borrow_mut().do_clear_gpu_cache(rv);
                                }
                            }),
                        );
                    }
                    self.op_type = ClearOp::Terminate;
                }
                ClearOp::Terminate => {
                    if let Some(callback) = self.callback.take() {
                        callback();
                    }
                    // Calling cache_cleared destroys this helper in C++. Here
                    // the caller keeps it alive until it returns.
                    if let Some(factory) = self.factory.upgrade() {
                        factory.cache_cleared(&self.cache);
                    }
                    rv = ERR_IO_PENDING; // breaks the loop
                }
            }
        }
    }
}

/// `GpuDiskCacheFactory`: keeps one `GpuDiskCache` for each profile directory.
///
/// The factory is always used through an `Rc`, because its caches point back
/// to it.
pub struct GpuDiskCacheFactory {
    env: Rc<dyn GpuDiskCacheEnv>,
    state: RefCell<FactoryState>,
}

#[derive(Default)]
struct FactoryState {
    /// `handle_to_path_map_`. The reserved handles are never removed.
    handle_to_path: HashMap<GpuDiskCacheHandle, PathBuf>,
    /// `path_to_handle_map_`.
    path_to_handle: HashMap<PathBuf, GpuDiskCacheHandle>,
    /// `handle_ref_counts_`: how often each handle was returned by
    /// `get_cache_handle` and not yet released.
    handle_ref_counts: HashMap<GpuDiskCacheHandle, u32>,
    /// `gpu_cache_map_`. Weak, because the caches are owned by their users.
    gpu_cache_map: HashMap<PathBuf, Weak<GpuDiskCache>>,
    /// `gpu_clear_map_`: the queue of clears for each cache.
    gpu_clear_map: HashMap<usize, VecDeque<Rc<RefCell<GpuDiskCacheClearHelper>>>>,
    /// `paths_with_recorded_size_`: never culled.
    paths_with_recorded_size: HashSet<PathBuf>,
    /// The next handle number. Handles are 32-bit integers.
    next_available_handle: i32,
}

impl GpuDiskCacheFactory {
    /// `GpuDiskCacheFactory::GpuDiskCacheFactory`.
    ///
    /// # Panics
    ///
    /// Panics if a reserved handle is not a reserved handle, as the C++ `CHECK`.
    pub fn new(env: Rc<dyn GpuDiskCacheEnv>, reserved_handles: &HandleToPathMap) -> Rc<Self> {
        let factory = Rc::new(Self {
            env,
            state: RefCell::new(FactoryState::default()),
        });
        {
            let mut state = factory.state.borrow_mut();
            for (handle, path) in reserved_handles {
                assert!(
                    gpu_command_buffer_s14::gpu_disk_cache_type::is_reserved_gpu_disk_cache_handle(
                        handle
                    ),
                    "reserved handle expected"
                );
                state.handle_to_path.insert(*handle, path.clone());
                state.path_to_handle.insert(path.clone(), *handle);
            }
        }
        factory
    }

    /// `GpuDiskCacheFactory::GetCacheHandle`. Returns the empty handle when the
    /// handles are used up.
    pub fn get_cache_handle(
        &self,
        cache_type: GpuDiskCacheType,
        path: &Path,
    ) -> GpuDiskCacheHandle {
        let mut state = self.state.borrow_mut();
        if let Some(handle) = state.path_to_handle.get(path).copied() {
            debug_assert!(get_handle_type(&handle) == cache_type);
            *state.handle_ref_counts.entry(handle).or_insert(0) += 1;
            return handle;
        }
        // The map is never culled while the handles are used up, and then
        // caching stops for the rest of the session.
        if state.next_available_handle == i32::MAX {
            return GpuDiskCacheHandle::Monostate;
        }
        let raw_handle = state.next_available_handle;
        state.next_available_handle += 1;
        let handle = match cache_type {
            GpuDiskCacheType::GlShaders => {
                GpuDiskCacheHandle::GlShader(GpuDiskCacheGlShaderHandle::new(raw_handle))
            }
            GpuDiskCacheType::DawnWebGPU => GpuDiskCacheHandle::DawnWebGPU(
                gpu_command_buffer_s14::gpu_disk_cache_type::GpuDiskCacheDawnWebGPUHandle::new(
                    raw_handle,
                ),
            ),
            GpuDiskCacheType::DawnGraphite => GpuDiskCacheHandle::DawnGraphite(
                gpu_command_buffer_s14::gpu_disk_cache_type::GpuDiskCacheDawnGraphiteHandle::new(
                    raw_handle,
                ),
            ),
        };
        state.handle_to_path.insert(handle, path.to_path_buf());
        state.path_to_handle.insert(path.to_path_buf(), handle);
        state.handle_ref_counts.insert(handle, 1);
        handle
    }

    /// `GpuDiskCacheFactory::ReleaseCacheHandle`.
    ///
    /// # Panics
    ///
    /// Panics if the path of `cache` has no handle, as the C++ `CHECK`.
    pub fn release_cache_handle(&self, cache: &GpuDiskCache) {
        let mut state = self.state.borrow_mut();
        let Some(handle) = state.path_to_handle.get(&cache.cache_path).copied() else {
            panic!("ReleaseCacheHandle of a path that has no handle");
        };
        // Reserved handles are never released.
        if gpu_command_buffer_s14::gpu_disk_cache_type::is_reserved_gpu_disk_cache_handle(&handle) {
            return;
        }
        let count = state.handle_ref_counts.get(&handle).copied().unwrap_or(0);
        debug_assert!(count > 0, "the reference count went below zero");
        if count > 1 {
            state.handle_ref_counts.insert(handle, count - 1);
            return;
        }
        state.handle_to_path.remove(&handle);
        state.handle_ref_counts.remove(&handle);
        state.path_to_handle.remove(&cache.cache_path);
    }

    /// `GpuDiskCacheFactory::Get`: the cache of `handle`, if it exists.
    pub fn get(&self, handle: &GpuDiskCacheHandle) -> Option<Rc<GpuDiskCache>> {
        let state = self.state.borrow();
        let path = state.handle_to_path.get(handle)?;
        state.gpu_cache_map.get(path).and_then(Weak::upgrade)
    }

    /// `GpuDiskCacheFactory::Create`. Returns `None` if `handle` has no path.
    /// The size of a cache is recorded the first time that its path is created.
    pub fn create(
        self: &Rc<Self>,
        handle: &GpuDiskCacheHandle,
        blob_loaded_cb: Option<BlobLoadedForCacheCallback>,
        cache_destroyed_cb: Option<CacheDestroyedCallback>,
        reset_handling: ResetHandling,
    ) -> Option<Rc<GpuDiskCache>> {
        debug_assert!(self.get(handle).is_none());
        let path = self.state.borrow().handle_to_path.get(handle).cloned()?;
        self.maybe_record_cache_size(handle, &path);
        let blob_loaded_cb: BlobLoadedCallback = match blob_loaded_cb {
            Some(callback) => {
                let handle = *handle;
                Rc::new(move |key: &[u8], blob: &[u8]| callback(&handle, key, blob))
            }
            None => Rc::new(|_: &[u8], _: &[u8]| {}),
        };
        let cache_destroyed_cb: Option<Box<dyn FnOnce()>> = cache_destroyed_cb.map(|callback| {
            let handle = *handle;
            Box::new(move || callback(&handle)) as Box<dyn FnOnce()>
        });
        Some(self.get_or_create_by_path(&path, blob_loaded_cb, cache_destroyed_cb, reset_handling))
    }

    /// `GpuDiskCacheFactory::GetOrCreateByPath`.
    fn get_or_create_by_path(
        self: &Rc<Self>,
        path: &Path,
        blob_loaded_cb: BlobLoadedCallback,
        cache_destroyed_cb: Option<Box<dyn FnOnce()>>,
        reset_handling: ResetHandling,
    ) -> Rc<GpuDiskCache> {
        let existing = self
            .state
            .borrow()
            .gpu_cache_map
            .get(path)
            .and_then(Weak::upgrade);
        if let Some(cache) = existing {
            return cache;
        }
        let cache = GpuDiskCache::new(self, path.to_path_buf(), blob_loaded_cb, cache_destroyed_cb);
        cache.init(reset_handling);
        cache
    }

    /// `GpuDiskCacheFactory::AddToCache`.
    fn add_to_cache(&self, path: &Path, cache: Weak<GpuDiskCache>) {
        self.state
            .borrow_mut()
            .gpu_cache_map
            .insert(path.to_path_buf(), cache);
    }

    /// `GpuDiskCacheFactory::RemoveFromCache`.
    fn remove_from_cache(&self, path: &Path) {
        self.state.borrow_mut().gpu_cache_map.remove(path);
    }

    /// `GpuDiskCacheFactory::MaybeRecordCacheSize`. Records the size at most once
    /// per path, in a task that runs later.
    fn maybe_record_cache_size(&self, handle: &GpuDiskCacheHandle, path: &Path) {
        if !RECORD_SHADER_CACHE_DISK_SIZE {
            return;
        }
        if !self
            .state
            .borrow_mut()
            .paths_with_recorded_size
            .insert(path.to_path_buf())
        {
            return;
        }
        let name = get_cache_name_for_metrics(handle);
        let histograms = self.env.histograms().clone();
        let path = path.to_path_buf();
        self.env.post_best_effort(Box::new(move || {
            record_shader_cache_disk_size(&histograms, name, &path);
        }));
    }

    /// `GpuDiskCacheFactory::ClearByCache`. A clear of the same cache waits for
    /// the clears before it. Runs `callback` at once when there is no cache.
    pub fn clear_by_cache(
        self: &Rc<Self>,
        cache: Option<Rc<GpuDiskCache>>,
        delete_begin: Time,
        delete_end: Time,
        callback: Box<dyn FnOnce()>,
    ) {
        let Some(cache) = cache else {
            callback();
            return;
        };
        let key = cache_key(&cache);
        let helper = GpuDiskCacheClearHelper::new_shared(
            self,
            Rc::clone(&cache),
            delete_begin,
            delete_end,
            callback,
        );
        let first = {
            let mut state = self.state.borrow_mut();
            let queue = state.gpu_clear_map.entry(key).or_default();
            queue.push_back(Rc::clone(&helper));
            queue.len() == 1
        };
        if first {
            helper.borrow_mut().clear();
        }
    }

    /// `GpuDiskCacheFactory::ClearByPath`. Runs `callback` at once when the path
    /// is empty or has no cache.
    pub fn clear_by_path(
        self: &Rc<Self>,
        path: &Path,
        delete_begin: Time,
        delete_end: Time,
        callback: Box<dyn FnOnce()>,
    ) {
        if path.as_os_str().is_empty() {
            callback();
            return;
        }
        let cache = self
            .state
            .borrow()
            .gpu_cache_map
            .get(path)
            .and_then(Weak::upgrade);
        self.clear_by_cache(cache, delete_begin, delete_end, callback);
    }

    /// `GpuDiskCacheFactory::CacheCleared`: removes the finished clear, and
    /// starts the next one of the same cache.
    fn cache_cleared(&self, cache: &GpuDiskCache) {
        let key = cache_key(cache);
        let (finished, next) = {
            let mut state = self.state.borrow_mut();
            let Some(queue) = state.gpu_clear_map.get_mut(&key) else {
                return;
            };
            let finished = queue.pop_front();
            let next = queue.front().cloned();
            if next.is_none() {
                state.gpu_clear_map.remove(&key);
            }
            (finished, next)
        };
        // The finished helper may hold the last reference to a cache, and
        // dropping a cache takes the state of the factory, so drop it here.
        drop(finished);
        if let Some(next) = next {
            next.borrow_mut().clear();
        }
    }
}
