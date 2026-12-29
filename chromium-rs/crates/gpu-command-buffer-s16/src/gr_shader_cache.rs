// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/gr_shader_cache.h` and `.cc`.
//!
//! [`GrShaderCache`] is the Skia persistent cache of the GPU process. It keeps
//! the shaders in a least recently used store with a size limit, writes new
//! entries to disk through [`Client::store_shader`], and reads the entries that
//! were loaded from disk.
//!
//! Differences from the C++, which are needed because the parts they use are in
//! no crate:
//! - The Skia `SkData` is [`SkData`], an `Arc` of the bytes. The Skia interface
//!   `GrContextOptions::PersistentCache` is the trait [`PersistentCache`].
//!   `gpu-command-buffer-s3` has a `GrDirectContext` trait for the memory dump,
//!   without `storeVkPipelineCacheData`, so the cache has its own trait
//!   [`GrDirectContext`] with that method.
//! - `base::MemoryConsumer` and its registration with the memory coordinator
//!   are not here. The caller passes the memory limit to
//!   [`GrShaderCache::on_update_memory_limit`] and
//!   [`GrShaderCache::on_release_memory`], and it passes whether the stateful
//!   memory pressure is used to [`GrShaderCache::new`]. The C++ asks for both
//!   each time.
//! - `base::HashingLRUCache` is a small LRU in this module. The C++ hash,
//!   `base::FastHash`, is not in any crate. `CacheKeyHash` uses the standard
//!   hasher of the key bytes instead, and keys are compared by their bytes.
//! - The `Gpu.GrShaderCacheLoadHitInCache` histogram goes to a
//!   [`GrShaderCacheHistograms`] trait, because the metrics of `chromium-base` are
//!   not `Send`. [`NoHistograms`] drops the samples.
//! - Tracing and the memory dump registration are left out. The dump itself is
//!   [`GrShaderCache::on_memory_dump`].

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};

use chrome_updater_s2::memory_cache::{
    ProcessMemoryDump, MEMORY_ALLOCATOR_DUMP_NAME_OBJECT_COUNT, MEMORY_ALLOCATOR_DUMP_NAME_SIZE,
    MEMORY_ALLOCATOR_DUMP_UNITS_BYTES, MEMORY_ALLOCATOR_DUMP_UNITS_OBJECTS,
};
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::strings::{base64_decode, base64_encode};
use gpu_command_buffer_s14::memory_limit::MemoryLimit;
use gpu_command_buffer_s14::service_utils::update_shader_cache_size_on_memory_limit;

/// `kGrShaderCacheLoad`: a temporary switch, enabled by default.
pub const GR_SHADER_CACHE_LOAD: Feature = Feature {
    name: "GrShaderCacheLoad",
    enabled_by_default: true,
};

/// The stand-in for `sk_sp<SkData>`: immutable bytes that are shared.
pub type SkData = Arc<Vec<u8>>;

/// `GrContextOptions::PersistentCache`: the cache that Skia reads and writes.
pub trait PersistentCache {
    /// `load(key)`: the data of the key, or `None`.
    fn load(&self, key: &[u8]) -> Option<SkData>;

    /// `store(key, data)`.
    fn store(&self, key: &[u8], data: &[u8]);
}

/// The part of `GrDirectContext` that the cache uses.
pub trait GrDirectContext {
    /// `storeVkPipelineCacheData()`.
    fn store_vk_pipeline_cache_data(&self);
}

/// The sink of the histograms of the cache.
pub trait GrShaderCacheHistograms: Send {
    /// `UMA_HISTOGRAM_BOOLEAN("Gpu.GrShaderCacheLoadHitInCache", hit)`.
    fn record_load_hit_in_cache(&self, hit: bool);
}

/// A [`GrShaderCacheHistograms`] that drops the samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoHistograms;

impl GrShaderCacheHistograms for NoHistograms {
    fn record_load_hit_in_cache(&self, _hit: bool) {}
}

/// The id of no client: `kInvalidClientId`.
const INVALID_CLIENT_ID: i32 = 0;

/// `GrShaderCache::Client`: receives the shaders that must be written to disk.
pub trait Client {
    /// `StoreShader(key, shader)`. The key is base64 text. The shader is bytes.
    fn store_shader(&mut self, key: &str, shader: &[u8]);
}

/// `GrShaderCache::ScopedCacheUse`: makes `client_id` the current client of the
/// calling thread until it is dropped.
pub struct ScopedCacheUse<'a> {
    cache: Option<&'a GrShaderCache>,
}

impl<'a> ScopedCacheUse<'a> {
    /// `ScopedCacheUse(cache, client_id)`. A null `cache` does nothing.
    pub fn new(cache: Option<&'a GrShaderCache>, client_id: i32) -> Self {
        if let Some(shader_cache) = cache {
            let mut state = shader_cache.lock();
            debug_assert_eq!(state.current_client_id(), INVALID_CLIENT_ID);
            debug_assert_ne!(client_id, INVALID_CLIENT_ID);
            state
                .current_client_id
                .insert(thread::current().id(), client_id);
        }
        Self { cache }
    }
}

impl Drop for ScopedCacheUse<'_> {
    fn drop(&mut self) {
        if let Some(shader_cache) = self.cache {
            shader_cache
                .lock()
                .current_client_id
                .remove(&thread::current().id());
        }
    }
}

/// `GrShaderCache::CacheKey`: the bytes of a key. Keys are equal when their
/// bytes are equal.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CacheKey {
    data: Arc<Vec<u8>>,
}

impl Hash for CacheKey {
    /// The hash of the key is the one of [`CacheKeyHash`], as the C++ table uses.
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(CacheKeyHash.hash(self));
    }
}

/// `GrShaderCache::CacheKeyHash`: the hash of a key. The C++ value is
/// `base::FastHash`, which no crate has, and whose values may change without
/// warning. Here it is the standard hasher of the bytes, which is not observable
/// since keys compare by their bytes.
#[derive(Clone, Copy, Debug, Default)]
struct CacheKeyHash;

impl CacheKeyHash {
    /// `operator()(const CacheKey& key)`.
    fn hash(&self, key: &CacheKey) -> u64 {
        let mut hasher = DefaultHasher::new();
        key.data.as_slice().hash(&mut hasher);
        hasher.finish()
    }
}

/// `GrShaderCache::CacheData`.
#[derive(Clone, Debug, Eq)]
struct CacheData {
    data: Arc<Vec<u8>>,
    /// Indicates that this cache entry needs to be written to the disk.
    pending_disk_write: bool,
    /// Indicates that this cache entry was loaded from the disk and has not been
    /// read yet.
    prefetched_but_not_read: bool,
}

impl CacheData {
    /// `CacheData(data)`.
    fn new(data: Arc<Vec<u8>>) -> Self {
        Self {
            data,
            pending_disk_write: true,
            prefetched_but_not_read: false,
        }
    }
}

impl PartialEq for CacheData {
    /// `CacheData::operator==`: only the data is compared, not the flags.
    fn eq(&self, other: &Self) -> bool {
        self.data == other.data
    }
}

/// `MakeString(data)`: a copy of the bytes of `data`. The C++ makes a
/// `std::string`; the bytes stay bytes here.
fn make_string(data: &SkData) -> Vec<u8> {
    data.as_slice().to_vec()
}

/// `MakeData(str)`: a copy of `bytes` as data.
fn make_data(bytes: &[u8]) -> SkData {
    Arc::new(bytes.to_vec())
}

/// `base::HashingLRUCache<CacheKey, CacheData>` with `NO_AUTO_EVICT`. The
/// entries are in order of use: the first one is the least recently used.
#[derive(Default)]
struct LruStore {
    /// The sequence number of each key.
    by_key: HashMap<CacheKey, u64>,
    /// The entries by sequence number. A larger number is used more recently.
    by_seq: BTreeMap<u64, (CacheKey, CacheData)>,
    next_seq: u64,
}

impl LruStore {
    fn len(&self) -> usize {
        self.by_seq.len()
    }

    /// `Get(key)`: the sequence number of the entry, which becomes the most
    /// recently used one.
    fn get(&mut self, key: &CacheKey) -> Option<u64> {
        let old_seq = *self.by_key.get(key)?;
        let (stored_key, data) = self.by_seq.remove(&old_seq)?;
        let seq = self.next_seq;
        self.next_seq += 1;
        self.by_key.insert(stored_key.clone(), seq);
        self.by_seq.insert(seq, (stored_key, data));
        Some(seq)
    }

    /// `Put(key, data)`: a new entry that is the most recently used one.
    fn put(&mut self, key: CacheKey, data: CacheData) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.by_key.insert(key.clone(), seq);
        self.by_seq.insert(seq, (key, data));
        seq
    }

    /// `Erase(it)`.
    fn erase(&mut self, seq: u64) -> Option<CacheData> {
        let (key, data) = self.by_seq.remove(&seq)?;
        self.by_key.remove(&key);
        Some(data)
    }

    /// `rbegin()`: the least recently used entry.
    fn least_recently_used(&self) -> Option<u64> {
        self.by_seq.keys().next().copied()
    }

    fn entry_mut(&mut self, seq: u64) -> Option<&mut CacheData> {
        self.by_seq.get_mut(&seq).map(|(_, data)| data)
    }

    fn data_mut_and_key(&mut self, seq: u64) -> Option<(CacheKey, &mut CacheData)> {
        self.by_seq
            .get_mut(&seq)
            .map(|(key, data)| (key.clone(), data))
    }
}

/// What the lock of the cache protects.
struct State {
    curr_size_bytes: usize,
    /// The current enforced limit, which depends on the memory pressure.
    current_max_size_bytes: usize,
    store: LruStore,
    client: Box<dyn Client + Send>,
    client_ids_to_cache_on_disk: BTreeSet<i32>,
    /// The client of each thread that uses the cache.
    current_client_id: HashMap<ThreadId, i32>,
    need_store_pipeline_cache: bool,
    histograms: Box<dyn GrShaderCacheHistograms>,
}

impl State {
    /// `current_client_id()`.
    fn current_client_id(&self) -> i32 {
        self.current_client_id
            .get(&thread::current().id())
            .copied()
            .unwrap_or(INVALID_CLIENT_ID)
    }

    /// `AddToCache(key, data)`: returns the sequence number of the new entry.
    fn add_to_cache(&mut self, key: CacheKey, data: CacheData) -> u64 {
        let size = data.data.len();
        let seq = self.store.put(key, data);
        self.curr_size_bytes += size;
        seq
    }

    /// `EraseFromCache(it)`.
    fn erase_from_cache(&mut self, seq: u64) {
        if let Some(data) = self.store.erase(seq) {
            debug_assert!(self.curr_size_bytes >= data.data.len());
            self.curr_size_bytes -= data.data.len();
        }
    }

    /// `EnforceLimits(size_needed)`. The loop stops when the store is empty, which
    /// the C++ does not check, since `size_needed` is at most the limit.
    fn enforce_limits(&mut self, size_needed: usize) {
        let limit = self.current_max_size_bytes;
        debug_assert!(size_needed <= limit);
        while size_needed + self.curr_size_bytes > limit {
            let Some(seq) = self.store.least_recently_used() else {
                break;
            };
            self.erase_from_cache(seq);
        }
    }

    /// `WriteToDisk(key, data)` for the entry `seq`.
    fn write_to_disk(&mut self, seq: u64) {
        debug_assert_ne!(self.current_client_id(), INVALID_CLIENT_ID);
        let client_id = self.current_client_id();
        let permitted = self.client_ids_to_cache_on_disk.contains(&client_id);
        let State { store, client, .. } = self;
        let Some((key, data)) = store.data_mut_and_key(seq) else {
            return;
        };
        if !data.pending_disk_write {
            return;
        }
        // Only cache the shader on disk if this client id is permitted.
        if !permitted {
            return;
        }
        data.pending_disk_write = false;
        let encoded_key = base64_encode(&make_string(&key.data));
        client.store_shader(&encoded_key, &make_string(&data.data));
    }
}

/// `gpu::raster::GrShaderCache`.
pub struct GrShaderCache {
    lock: Mutex<State>,
    cache_size_limit: usize,
    /// Whether the memory limit is stateful. The C++ asks the memory coordinator.
    stateful_memory_pressure: bool,
    features: FeatureList,
    /// The thread on which the cache is made. Some methods run only there.
    gpu_main_thread: ThreadId,
}

impl GrShaderCache {
    /// `GrShaderCache(max_cache_size_bytes, client)`, with the histograms as
    /// `histograms`.
    pub fn new(
        max_cache_size_bytes: usize,
        client: Box<dyn Client + Send>,
        histograms: Box<dyn GrShaderCacheHistograms>,
        stateful_memory_pressure: bool,
        features: FeatureList,
    ) -> Self {
        Self {
            lock: Mutex::new(State {
                curr_size_bytes: 0,
                current_max_size_bytes: max_cache_size_bytes,
                store: LruStore::default(),
                client,
                client_ids_to_cache_on_disk: BTreeSet::new(),
                current_client_id: HashMap::new(),
                need_store_pipeline_cache: false,
                histograms,
            }),
            cache_size_limit: max_cache_size_bytes,
            stateful_memory_pressure,
            features,
            gpu_main_thread: thread::current().id(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `PopulateCache(key, data)`: adds an entry that was read from disk. `key` is
    /// base64 text, as the disk cache stores it.
    pub fn populate_cache(&self, key: &str, data: &[u8]) {
        let mut state = self.lock();
        // A key that does not decode is taken as empty.
        let decoded_key = base64_decode(key).unwrap_or_default();
        let cache_key = CacheKey {
            data: make_data(&decoded_key),
        };
        if data.len() > self.current_size_limit(&state) {
            return;
        }
        state.enforce_limits(data.len());
        // If we already have this in the cache, Skia may have stored it before it
        // was loaded off the disk cache. The latest version is kept.
        if state.store.get(&cache_key).is_some() {
            return;
        }
        let cache_data = CacheData::new(make_data(data));
        let seq = state.add_to_cache(cache_key, cache_data);
        // This was loaded off the disk cache, so it is not pushed back for a write.
        if let Some(entry) = state.store.entry_mut(seq) {
            entry.pending_disk_write = false;
            entry.prefetched_but_not_read = true;
        }
    }

    /// `CacheClientIdOnDisk(client_id)`.
    pub fn cache_client_id_on_disk(&self, client_id: i32) {
        self.lock().client_ids_to_cache_on_disk.insert(client_id);
    }

    /// `OnMemoryDump(args, pmd)`. Returns true, as the C++ does.
    pub fn on_memory_dump(&self, pmd: &mut dyn ProcessMemoryDump) -> bool {
        let state = self.lock();
        let dump_name = format!(
            "gpu/shader_cache/gr_shader_cache/cache_0x{:X}",
            std::ptr::from_ref(self) as usize
        );
        pmd.add_scalar(
            &dump_name,
            MEMORY_ALLOCATOR_DUMP_NAME_SIZE,
            MEMORY_ALLOCATOR_DUMP_UNITS_BYTES,
            state.curr_size_bytes as u64,
        );
        pmd.add_scalar(
            &dump_name,
            MEMORY_ALLOCATOR_DUMP_NAME_OBJECT_COUNT,
            MEMORY_ALLOCATOR_DUMP_UNITS_OBJECTS,
            state.store.len() as u64,
        );
        true
    }

    /// `OnUpdateMemoryLimit()`, with the limit that the memory coordinator gives.
    /// It changes the target size without evicting anything, and only when the
    /// stateful memory pressure is used.
    pub fn on_update_memory_limit(&self, memory_limit: MemoryLimit) {
        let mut state = self.lock();
        if self.stateful_memory_pressure {
            let clamped_memory_limit = memory_limit.clamp(
                MemoryLimit::critical_pressure_threshold(),
                MemoryLimit::no_pressure_threshold(),
            );
            let target_limit = update_shader_cache_size_on_memory_limit(
                self.cache_size_limit,
                clamped_memory_limit,
                &self.features,
            );
            state.current_max_size_bytes = state.curr_size_bytes.max(target_limit);
        }
    }

    /// `OnReleaseMemory()`, with the limit that the memory coordinator gives.
    pub fn on_release_memory(&self, memory_limit: MemoryLimit) {
        let mut state = self.lock();
        let clamped_memory_limit = memory_limit.clamp(
            MemoryLimit::critical_pressure_threshold(),
            MemoryLimit::no_pressure_threshold(),
        );
        let target_limit = update_shader_cache_size_on_memory_limit(
            self.cache_size_limit,
            clamped_memory_limit,
            &self.features,
        );
        state.current_max_size_bytes = target_limit;
        state.enforce_limits(0);
        if !self.stateful_memory_pressure {
            state.current_max_size_bytes = self.cache_size_limit;
        }
    }

    /// `num_cache_entries()`.
    pub fn num_cache_entries(&self) -> usize {
        self.lock().store.len()
    }

    /// `curr_size_bytes_for_testing()`.
    pub fn curr_size_bytes_for_testing(&self) -> usize {
        self.lock().curr_size_bytes
    }

    /// `StoreVkPipelineCacheIfNeeded(gr_context)`. Only the GPU main thread may
    /// call it.
    pub fn store_vk_pipeline_cache_if_needed(&self, gr_context: &dyn GrDirectContext) {
        debug_assert_eq!(thread::current().id(), self.gpu_main_thread);
        let need_store_pipeline_cache = self.lock().need_store_pipeline_cache;
        if need_store_pipeline_cache {
            gr_context.store_vk_pipeline_cache_data();
            self.lock().need_store_pipeline_cache = false;
        }
    }

    /// `GetCurrentCacheSizeLimit()`.
    fn current_size_limit(&self, state: &State) -> usize {
        state.current_max_size_bytes
    }
}

impl PersistentCache for GrShaderCache {
    /// `load(key)`.
    fn load(&self, key: &[u8]) -> Option<SkData> {
        if !self.features.is_enabled(&GR_SHADER_CACHE_LOAD) {
            return None;
        }
        let mut state = self.lock();
        debug_assert_ne!(state.current_client_id(), INVALID_CLIENT_ID);
        let cache_key = CacheKey {
            data: Arc::new(key.to_vec()),
        };
        let seq = state.store.get(&cache_key);
        state.histograms.record_load_hit_in_cache(seq.is_some());
        let seq = seq?;
        let entry = state.store.entry_mut(seq)?;
        let prefetched = entry.prefetched_but_not_read;
        entry.prefetched_but_not_read = false;
        if prefetched {
            // Skia loaded a shader that was loaded from the disk. It may alter the
            // pipeline cache, so the cache is stored later, when the GPU is idle.
            state.need_store_pipeline_cache = true;
        }
        state.write_to_disk(seq);
        state
            .store
            .entry_mut(seq)
            .map(|entry| Arc::clone(&entry.data))
    }

    /// `store(key, data)`.
    fn store(&self, key: &[u8], data: &[u8]) {
        let mut state = self.lock();
        debug_assert_ne!(state.current_client_id(), INVALID_CLIENT_ID);
        let cache_key = CacheKey {
            data: make_data(key),
        };
        if data.len() > self.current_size_limit(&state) {
            return;
        }
        state.enforce_limits(data.len());
        if let Some(existing) = state.store.get(&cache_key) {
            // Skia may ignore the cached entry and regenerate a shader if it fails
            // to link, in which case the latest version replaces the current one.
            state.erase_from_cache(existing);
        }
        let cache_data = CacheData::new(make_data(data));
        let seq = state.add_to_cache(cache_key, cache_data);
        state.write_to_disk(seq);
        // Skia just stored a new shader. It may alter the pipeline cache, so the
        // cache is stored later, when the GPU is idle.
        state.need_store_pipeline_cache = true;
    }
}

#[cfg(test)]
mod tests;
