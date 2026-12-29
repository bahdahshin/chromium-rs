// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/dawn_caching_interface.h` and `.cc`.
//!
//! [`DawnCachingInterface`] is the C++ pure virtual class. [`DawnInMemoryCache`]
//! is its implementation over a [`MemoryCache`], and
//! [`DawnCachingInterfaceFactory`] makes the caches and keeps the backends of
//! the handles.
//!
//! The memory coordinator and the tracing registration are not here: the
//! `MemoryDumpManager` is tracing, which is left out, and the stateful memory
//! pressure is a bool that the caller passes to [`MemoryCache::new`].

use std::collections::HashMap;
use std::sync::Arc;

use chrome_updater_s2::memory_cache::{MemoryCache, ProcessMemoryDump};
use chromium_base::feature::FeatureList;
use gpu_command_buffer_s14::gpu_disk_cache_type::{
    get_handle_type, GpuDiskCacheHandle, GpuDiskCacheType,
};
use gpu_command_buffer_s14::memory_limit::MemoryLimit;

/// `gpu::webgpu::DawnCachingInterface`: the cache that Dawn reads and writes.
pub trait DawnCachingInterface {
    /// `FindKey(key)`: the size of the data of the key, or 0 if there is none.
    fn find_key(&self, key: &[u8]) -> usize;

    /// `LoadData(key, dst)`: copies the data of the key into `dst`, if the data
    /// fits in `dst`. Returns the size of the data, or 0 if nothing was copied.
    fn load_data(&self, key: &[u8], dst: &mut [u8]) -> usize;

    /// `StoreData(key, src)`.
    fn store_data(&self, key: &[u8], src: &[u8]);
}

/// `DawnInMemoryCache::CacheBlobCallback`: receives every stored entry, so that
/// it can be written to disk. The C++ callback takes two strings.
pub type CacheBlobCallback = Box<dyn Fn(&[u8], &[u8])>;

/// `gpu::webgpu::DawnInMemoryCache`: a [`DawnCachingInterface`] over a
/// [`MemoryCache`]. The backend may be missing, when the factory could not make
/// one; then the cache does nothing.
pub struct DawnInMemoryCache {
    /// The caching interface owns a reference to the backend.
    memory_cache_backend: Option<Arc<MemoryCache>>,
    /// Stores the entries to persistent disk, if it is set.
    cache_blob_callback: Option<CacheBlobCallback>,
}

impl DawnInMemoryCache {
    /// The C++ constructor is private: the factory makes the caches.
    fn new(
        backend: Option<Arc<MemoryCache>>,
        cache_blob_callback: Option<CacheBlobCallback>,
    ) -> Self {
        Self {
            memory_cache_backend: backend,
            cache_blob_callback,
        }
    }

    /// `memory_cache()`: the backend, if there is one.
    fn memory_cache(&self) -> Option<&Arc<MemoryCache>> {
        self.memory_cache_backend.as_ref()
    }
}

impl DawnCachingInterface for DawnInMemoryCache {
    fn find_key(&self, key: &[u8]) -> usize {
        let Some(cache) = self.memory_cache() else {
            return 0;
        };
        match cache.find(key) {
            Some(entry) => entry.data_size(),
            None => 0,
        }
    }

    fn load_data(&self, key: &[u8], dst: &mut [u8]) -> usize {
        let Some(cache) = self.memory_cache() else {
            return 0;
        };
        let Some(entry) = cache.find(key) else {
            return 0;
        };
        let src = entry.data();
        // The data is copied only if it fits, and it is then copied to the
        // start of `dst`.
        match dst.get_mut(..src.len()) {
            Some(prefix) => {
                prefix.copy_from_slice(src);
                entry.data_size()
            }
            None => 0,
        }
    }

    fn store_data(&self, key: &[u8], src: &[u8]) {
        let Some(cache) = self.memory_cache() else {
            return;
        };
        if src.is_empty() {
            return;
        }
        let _ = cache.store(key, src);
        // Send the cache entry to be stored on the host side, if applicable.
        if let Some(callback) = &self.cache_blob_callback {
            callback(key, src);
        }
    }
}

/// Makes a backend for a factory. It returns `None` when a backend cannot be
/// made.
pub type BackendFactory = Box<dyn Fn() -> Option<Arc<MemoryCache>>>;

/// `gpu::webgpu::DawnCachingInterfaceFactory`: makes the caches, and keeps one
/// backend for each handle until the handle is released.
pub struct DawnCachingInterfaceFactory {
    /// Factory to create backends.
    backend_factory: BackendFactory,
    /// The feature flags that the backends read when the memory limit changes.
    features: FeatureList,
    /// The backends of the handles.
    backends: HashMap<GpuDiskCacheHandle, Arc<MemoryCache>>,
    /// The memory limit that the factory last got. New backends take it.
    current_memory_limit: MemoryLimit,
}

impl DawnCachingInterfaceFactory {
    /// `DawnCachingInterfaceFactory(factory)`.
    pub fn new(backend_factory: BackendFactory, features: FeatureList) -> Self {
        Self {
            backend_factory,
            features,
            backends: HashMap::new(),
            current_memory_limit: MemoryLimit::no_pressure_threshold(),
        }
    }

    /// `DawnCachingInterfaceFactory()`. The C++ default backend is
    /// `MemoryCache(GetDefaultGpuDiskCacheSize())`, which reads the command line
    /// and the feature flags. Here the caller gives that size, and whether the
    /// stateful memory pressure is used.
    pub fn with_default_backend(
        max_cache_size: usize,
        should_use_stateful_memory_pressure: bool,
        features: FeatureList,
    ) -> Self {
        Self::new(
            Box::new(move || {
                Some(MemoryCache::new(
                    max_cache_size,
                    should_use_stateful_memory_pressure,
                ))
            }),
            features,
        )
    }

    /// `CreateInstance(handle, callback)`: a cache of the handle's backend. The
    /// factory keeps the backend until [`Self::release_handle`].
    pub fn create_instance(
        &mut self,
        handle: GpuDiskCacheHandle,
        callback: Option<CacheBlobCallback>,
    ) -> Box<DawnInMemoryCache> {
        let backend = self.get_or_create_memory_cache(handle);
        Box::new(DawnInMemoryCache::new(backend, callback))
    }

    /// `CreateInstance()`: a cache with its own backend, which is not kept by the
    /// factory. Used for incognito caches that must not be persisted.
    pub fn create_instance_in_memory(&self) -> Box<DawnInMemoryCache> {
        Box::new(DawnInMemoryCache::new((self.backend_factory)(), None))
    }

    /// `ReleaseHandle(handle)`: releases the factory's reference to the handle's
    /// backend.
    pub fn release_handle(&mut self, handle: &GpuDiskCacheHandle) {
        debug_assert!(is_dawn_handle(handle));
        self.backends.remove(handle);
    }

    /// `OnReleaseMemory(memory_limit)`: evicts down to `memory_limit`.
    ///
    /// # Panics
    ///
    /// Panics if a backend of another kind of handle is kept. This is the C++
    /// `CHECK`.
    pub fn on_release_memory(&mut self, memory_limit: MemoryLimit) {
        self.current_memory_limit = memory_limit;
        for (handle, backend) in &self.backends {
            assert!(
                is_dawn_handle(handle),
                "the backends of the factory are Dawn caches"
            );
            backend.on_release_memory(memory_limit, &self.features);
        }
    }

    /// `OnUpdateMemoryLimit(memory_limit)`: sets the target size without
    /// evicting anything.
    pub fn on_update_memory_limit(&mut self, memory_limit: MemoryLimit) {
        self.current_memory_limit = memory_limit;
        for backend in self.backends.values() {
            backend.on_update_memory_limit(memory_limit, &self.features);
        }
    }

    /// `OnMemoryDump(args, pmd)`. `is_background` is true when the dump is at the
    /// background level of detail. Returns true, as the C++ does.
    pub fn on_memory_dump(&self, is_background: bool, pmd: &mut dyn ProcessMemoryDump) -> bool {
        for (handle, backend) in &self.backends {
            match handle {
                GpuDiskCacheHandle::DawnGraphite(_) => {
                    // There should only be a single graphite cache.
                    backend.on_memory_dump("gpu/shader_cache/graphite_cache", pmd);
                }
                GpuDiskCacheHandle::DawnWebGPU(webgpu) if !is_background => {
                    // In memory only webgpu caches are not in `backends`, so they
                    // produce no dump.
                    let dump_name = format!("gpu/shader_cache/webgpu_cache_0x{:X}", webgpu.value());
                    backend.on_memory_dump(&dump_name, pmd);
                }
                _ => {}
            }
        }
        true
    }

    /// `GetOrCreateMemoryCache(handle)`: the backend of the handle. A new backend
    /// takes the current memory limit, and is kept if it was made.
    fn get_or_create_memory_cache(
        &mut self,
        handle: GpuDiskCacheHandle,
    ) -> Option<Arc<MemoryCache>> {
        debug_assert!(is_dawn_handle(&handle));
        if let Some(backend) = self.backends.get(&handle) {
            return Some(Arc::clone(backend));
        }
        let backend = (self.backend_factory)()?;
        backend.on_update_memory_limit(self.current_memory_limit, &self.features);
        self.backends.insert(handle, Arc::clone(&backend));
        Some(backend)
    }
}

/// True for the handles of Dawn caches, which are the only ones the factory
/// keeps.
fn is_dawn_handle(handle: &GpuDiskCacheHandle) -> bool {
    matches!(
        get_handle_type(handle),
        GpuDiskCacheType::DawnWebGPU | GpuDiskCacheType::DawnGraphite
    )
}

#[cfg(test)]
mod tests;
