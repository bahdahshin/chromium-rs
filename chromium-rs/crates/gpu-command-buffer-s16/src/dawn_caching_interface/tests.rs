// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `gpu/command_buffer/service/dawn_caching_interface_unittest.cc`.
//!
//! The C++ `base::kStatefulMemoryPressure` feature is in no crate. Each test
//! passes its state as the `should_use_stateful_memory_pressure` argument of
//! the backend. The feature flags that are in a crate, such as
//! `AGGRESSIVE_SHADER_CACHE_LIMITS`, are set on the [`FeatureList`].

use std::cell::RefCell;
use std::rc::Rc;

use chrome_updater_s2::memory_cache::MemoryCache;
use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use gpu_command_buffer_s14::gpu_disk_cache_type::{
    GpuDiskCacheDawnGraphiteHandle, GpuDiskCacheDawnWebGPUHandle, GpuDiskCacheHandle,
};
use gpu_command_buffer_s14::memory_limit::MemoryLimit;
use gpu_config_s1::gpu_finch_features::AGGRESSIVE_SHADER_CACHE_LIMITS;
use gpu_config_s1::gpu_preferences::get_default_gpu_disk_cache_size;

use super::*;

/// The (key, blob) pairs that the host side callback received.
type StoredBlobs = Vec<(Vec<u8>, Vec<u8>)>;

const KEY: &[u8] = b"cache key";
const DATA: &[u8] = b"some data";

fn webgpu_handle(value: i32) -> GpuDiskCacheHandle {
    GpuDiskCacheHandle::DawnWebGPU(GpuDiskCacheDawnWebGPUHandle::new(value))
}

fn graphite_handle() -> GpuDiskCacheHandle {
    GpuDiskCacheHandle::DawnGraphite(GpuDiskCacheDawnGraphiteHandle::new(2))
}

/// `DawnCachingInterfaceFactory factory_` of the fixture: the default backend.
fn default_factory() -> DawnCachingInterfaceFactory {
    let features = FeatureList::default();
    let size = get_default_gpu_disk_cache_size(&CommandLine::default(), &features);
    DawnCachingInterfaceFactory::with_default_backend(size, false, features)
}

/// A factory whose backends are `MemoryCache(cache_size)`, with the stateful
/// memory pressure as `stateful`.
fn factory_with_cache_size(
    cache_size: usize,
    stateful: bool,
    features: FeatureList,
) -> DawnCachingInterfaceFactory {
    DawnCachingInterfaceFactory::new(
        Box::new(move || Some(MemoryCache::new(cache_size, stateful))),
        features,
    )
}

/// A feature list with `AGGRESSIVE_SHADER_CACHE_LIMITS` set to `enabled`.
fn features_with_aggressive(enabled: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&AGGRESSIVE_SHADER_CACHE_LIMITS, enabled);
    features
}

fn moderate() -> MemoryLimit {
    MemoryLimit::moderate_pressure_threshold()
}

fn critical() -> MemoryLimit {
    MemoryLimit::critical_pressure_threshold()
}

fn no_pressure() -> MemoryLimit {
    MemoryLimit::no_pressure_threshold()
}

#[test]
fn load_nonexistent_size() {
    let mut factory = default_factory();
    let interface = factory.create_instance(webgpu_handle(1), None);
    assert_eq!(0, interface.find_key(KEY));
}

#[test]
fn store_then_load_same_interface() {
    let mut factory = default_factory();
    let interface = factory.create_instance(webgpu_handle(1), None);
    interface.store_data(KEY, DATA);
    let mut buffer = [0u8; DATA.len()];
    assert_eq!(DATA.len(), interface.find_key(KEY));
    assert_eq!(DATA.len(), interface.load_data(KEY, &mut buffer));
    assert_eq!(DATA, buffer.as_slice());
}

#[test]
fn load_partial_data() {
    let mut factory = default_factory();
    let interface = factory.create_instance(webgpu_handle(1), None);
    interface.store_data(KEY, DATA);
    // Should return 0 because of size mismatch.
    let mut buffer = [0u8; DATA.len() / 2];
    assert_eq!(0, interface.load_data(KEY, &mut buffer));
}

#[test]
fn load_larger_buffer() {
    let mut factory = default_factory();
    let interface = factory.create_instance(webgpu_handle(1), None);
    interface.store_data(KEY, DATA);
    // Should return kDataSize and only copy kDataSize bytes.
    let mut buffer = [0u8; DATA.len() * 2];
    assert_eq!(DATA.len(), interface.load_data(KEY, &mut buffer));
    assert_eq!(DATA, buffer.get(..DATA.len()).unwrap_or_default());
}

#[test]
fn store_then_load_same_handle() {
    let mut factory = default_factory();
    let store_interface = factory.create_instance(webgpu_handle(1), None);
    store_interface.store_data(KEY, DATA);
    let load_interface = factory.create_instance(webgpu_handle(1), None);
    let mut buffer = [0u8; DATA.len()];
    assert_eq!(DATA.len(), load_interface.find_key(KEY));
    assert_eq!(DATA.len(), load_interface.load_data(KEY, &mut buffer));
    assert_eq!(DATA, buffer.as_slice());
}

#[test]
fn store_destroy_then_load_same_handle() {
    let mut factory = default_factory();
    let store_interface = factory.create_instance(webgpu_handle(1), None);
    store_interface.store_data(KEY, DATA);
    drop(store_interface);
    let load_interface = factory.create_instance(webgpu_handle(1), None);
    let mut buffer = [0u8; DATA.len()];
    assert_eq!(DATA.len(), load_interface.find_key(KEY));
    assert_eq!(DATA.len(), load_interface.load_data(KEY, &mut buffer));
    assert_eq!(DATA, buffer.as_slice());
}

/// If the handle is released before a new cache is created, the new cache should
/// use a new in-memory cache.
#[test]
fn store_release_then_load() {
    let mut factory = default_factory();
    let store_interface = factory.create_instance(webgpu_handle(1), None);
    store_interface.store_data(KEY, DATA);
    drop(store_interface);
    factory.release_handle(&webgpu_handle(1));
    let load_interface = factory.create_instance(webgpu_handle(1), None);
    assert_eq!(0, load_interface.find_key(KEY));
}

#[test]
fn incognito_caches_do_not_share() {
    let factory = default_factory();
    let interface_1 = factory.create_instance_in_memory();
    interface_1.store_data(KEY, DATA);
    let interface_2 = factory.create_instance_in_memory();
    assert_eq!(0, interface_2.find_key(KEY));
}

#[test]
fn unable_to_create_backend() {
    // This factory mimics what happens when we are unable to create a backend.
    let mut factory = DawnCachingInterfaceFactory::new(Box::new(|| None), FeatureList::default());
    // Without an actual backend, all loads and stores should do nothing.
    {
        let incognito_interface = factory.create_instance_in_memory();
        incognito_interface.store_data(KEY, DATA);
        assert_eq!(0, incognito_interface.find_key(KEY));
    }
    {
        let handle_interface = factory.create_instance(webgpu_handle(1), None);
        handle_interface.store_data(KEY, DATA);
        assert_eq!(0, handle_interface.find_key(KEY));
    }
}

#[test]
fn store_triggers_host_side() {
    let stored: Rc<RefCell<StoredBlobs>> = Rc::new(RefCell::new(Vec::new()));
    let recorder = Rc::clone(&stored);
    let mut factory = default_factory();
    let dawn_caching_interface = factory.create_instance(
        webgpu_handle(1),
        Some(Box::new(move |key: &[u8], blob: &[u8]| {
            recorder.borrow_mut().push((key.to_vec(), blob.to_vec()));
        })),
    );
    dawn_caching_interface.store_data(KEY, DATA);
    assert_eq!(*stored.borrow(), vec![(KEY.to_vec(), DATA.to_vec())]);
}

#[test]
fn test_max_size_eviction() {
    // Verifies that a cache size that should only fit one entry will only keep
    // one entry in memory.
    const KEY1: &[u8] = b"1";
    const DATA1: &[u8] = b"1";
    const KEY2: &[u8] = b"2";
    const DATA2: &[u8] = b"2";
    const KEY_SIZE: usize = KEY1.len();
    const DATA_SIZE: usize = DATA1.len();
    const CACHE_SIZE: usize = 2 * KEY_SIZE + 2 * DATA_SIZE - 1;
    let factory = factory_with_cache_size(CACHE_SIZE, false, FeatureList::default());
    let interface = factory.create_instance_in_memory();
    interface.store_data(KEY1, DATA1);
    interface.store_data(KEY2, DATA2);
    assert_eq!(0, interface.find_key(KEY1));
    assert_eq!(DATA_SIZE, interface.find_key(KEY2));
}

#[test]
fn test_lru_eviction() {
    // Verifies that a cache size that should only fit two entries evicts the
    // proper entry when a third one is stored.
    const KEY1: &[u8] = b"1";
    const DATA1: &[u8] = b"1";
    const KEY2: &[u8] = b"2";
    const DATA2: &[u8] = b"2";
    const KEY3: &[u8] = b"3";
    const DATA3: &[u8] = b"3";
    const KEY_SIZE: usize = KEY1.len();
    const DATA_SIZE: usize = DATA1.len();
    const CACHE_SIZE: usize = 3 * KEY_SIZE + 3 * DATA_SIZE - 1;
    let factory = factory_with_cache_size(CACHE_SIZE, false, FeatureList::default());
    // Even though Key1 was stored first, because we loaded it once, Key2 should
    // be the one to be evicted when Key3 is added.
    let interface = factory.create_instance_in_memory();
    interface.store_data(KEY1, DATA1);
    interface.store_data(KEY2, DATA2);
    assert_eq!(DATA_SIZE, interface.find_key(KEY1));
    interface.store_data(KEY3, DATA3);
    assert_eq!(DATA_SIZE, interface.find_key(KEY1));
    assert_eq!(0, interface.find_key(KEY2));
    assert_eq!(DATA_SIZE, interface.find_key(KEY3));
}

/// Entries that are too large for the size of the cache are not cached and do
/// not cause any crashes. This is a regression test for dawn:2034.
#[test]
fn test_very_large_entry_size() {
    const SMALL: &[u8] = b"1";
    const LARGE: &[u8] = b"11111";
    const CACHE_SIZE: usize = LARGE.len() - 1;
    let factory = factory_with_cache_size(CACHE_SIZE, false, FeatureList::default());
    let interface = factory.create_instance_in_memory();
    // When the key is larger than the cache size but the value is not, caching
    // fails.
    interface.store_data(LARGE, SMALL);
    assert_eq!(0, interface.find_key(LARGE));
    // When the key is smaller than the cache size, but the value is not,
    // caching fails.
    interface.store_data(SMALL, LARGE);
    assert_eq!(0, interface.find_key(SMALL));
    // When the both the key and the value is larger than the cache size,
    // caching fails.
    interface.store_data(LARGE, LARGE);
    assert_eq!(0, interface.find_key(LARGE));
}

#[test]
fn test_memory_pressure_critical() {
    // Verifies that on PurgeMemory the cache becomes empty for critical pressure
    // levels without the `AGGRESSIVE_SHADER_CACHE_LIMITS` feature flag. The memory
    // limit does not persist: see `on_release_memory_limit_persists_stateful`.
    const KEY1: &[u8] = b"1";
    const DATA1: &[u8] = b"1";
    const KEY_SIZE: usize = KEY1.len();
    const DATA_SIZE: usize = DATA1.len();
    const CACHE_SIZE: usize = 2 * KEY_SIZE + 2 * DATA_SIZE - 1;
    let mut factory = factory_with_cache_size(CACHE_SIZE, false, FeatureList::default());
    let interfaces = [
        factory.create_instance(graphite_handle(), None),
        factory.create_instance(webgpu_handle(1), None),
    ];
    for interface in &interfaces {
        interface.store_data(KEY1, DATA1);
        assert_eq!(DATA_SIZE, interface.find_key(KEY1));
        factory.on_release_memory(critical());
        assert_eq!(0, interface.find_key(KEY1));
    }
}

#[test]
fn test_aggressive_cache_and_memory_pressure() {
    // The Android expectation is not ported: that branch is for another system.
    const KEY1: &[u8] = b"1";
    const DATA1: &[u8] = b"1";
    const KEY_SIZE: usize = KEY1.len();
    const DATA_SIZE: usize = DATA1.len();
    const CACHE_SIZE: usize = 2 * KEY_SIZE + 2 * DATA_SIZE - 1;
    let mut factory = factory_with_cache_size(CACHE_SIZE, false, features_with_aggressive(true));
    let interfaces = [
        factory.create_instance(graphite_handle(), None),
        factory.create_instance(webgpu_handle(1), None),
    ];
    for interface in &interfaces {
        interface.store_data(KEY1, DATA1);
        assert_eq!(DATA_SIZE, interface.find_key(KEY1));
        factory.on_release_memory(moderate());
        assert_eq!(DATA_SIZE, interface.find_key(KEY1));
        factory.on_release_memory(critical());
        assert_eq!(0, interface.find_key(KEY1));
    }
}

#[test]
fn on_update_memory_limit_stateful() {
    const KEY1: &[u8] = b"key1";
    const DATA1: &[u8] = b"data1";
    const KEY2: &[u8] = b"key2";
    const DATA2: &[u8] = b"data2";
    const SINGLE_ENTRY_SIZE: usize = KEY1.len() + DATA1.len();
    const CACHE_SIZE: usize = 4 * SINGLE_ENTRY_SIZE;
    let mut factory = factory_with_cache_size(CACHE_SIZE, true, FeatureList::default());
    let interface_graphite = factory.create_instance(graphite_handle(), None);
    let interface_webgpu = factory.create_instance(webgpu_handle(1), None);
    interface_graphite.store_data(KEY1, DATA1);
    interface_graphite.store_data(KEY2, DATA2);
    interface_webgpu.store_data(KEY1, DATA1);
    interface_webgpu.store_data(KEY2, DATA2);
    assert_eq!(DATA1.len(), interface_graphite.find_key(KEY1));
    assert_eq!(DATA2.len(), interface_graphite.find_key(KEY2));
    assert_eq!(DATA1.len(), interface_webgpu.find_key(KEY1));
    assert_eq!(DATA2.len(), interface_webgpu.find_key(KEY2));

    factory.on_update_memory_limit(moderate());
    assert_eq!(DATA1.len(), interface_graphite.find_key(KEY1));
    assert_eq!(DATA2.len(), interface_graphite.find_key(KEY2));
    assert_eq!(DATA1.len(), interface_webgpu.find_key(KEY1));
    assert_eq!(DATA2.len(), interface_webgpu.find_key(KEY2));

    factory.on_release_memory(moderate());
    assert_eq!(0, interface_graphite.find_key(KEY1));
    assert_eq!(DATA2.len(), interface_graphite.find_key(KEY2));
    assert_eq!(0, interface_webgpu.find_key(KEY1));
    assert_eq!(DATA2.len(), interface_webgpu.find_key(KEY2));

    factory.on_release_memory(critical());
    assert_eq!(0, interface_graphite.find_key(KEY1));
    assert_eq!(0, interface_graphite.find_key(KEY2));
    assert_eq!(0, interface_webgpu.find_key(KEY1));
    assert_eq!(0, interface_webgpu.find_key(KEY2));

    factory.on_update_memory_limit(no_pressure());
    interface_graphite.store_data(KEY1, DATA1);
    interface_webgpu.store_data(KEY1, DATA1);
    assert_eq!(DATA1.len(), interface_graphite.find_key(KEY1));
    assert_eq!(DATA1.len(), interface_webgpu.find_key(KEY1));
}

#[test]
fn newly_created_backend_respects_memory_limit() {
    const KEY1: &[u8] = b"key1";
    const DATA1: &[u8] = b"data1";
    const SINGLE_ENTRY_SIZE: usize = KEY1.len() + DATA1.len();
    const CACHE_SIZE: usize = 4 * SINGLE_ENTRY_SIZE;
    let mut factory = factory_with_cache_size(CACHE_SIZE, true, FeatureList::default());
    factory.on_update_memory_limit(critical());
    let interface = factory.create_instance(graphite_handle(), None);
    interface.store_data(KEY1, DATA1);
    assert_eq!(0, interface.find_key(KEY1));
    factory.on_update_memory_limit(no_pressure());
    interface.store_data(KEY1, DATA1);
    assert_eq!(DATA1.len(), interface.find_key(KEY1));
}

#[test]
fn on_release_memory_limit_persists_stateful() {
    const KEY1: &[u8] = b"key1";
    const DATA1: &[u8] = b"data1";
    const SINGLE_ENTRY_SIZE: usize = KEY1.len() + DATA1.len();
    const CACHE_SIZE: usize = 4 * SINGLE_ENTRY_SIZE;
    let mut factory = factory_with_cache_size(CACHE_SIZE, true, features_with_aggressive(false));
    let interface_graphite = factory.create_instance(graphite_handle(), None);
    let interface_webgpu = factory.create_instance(webgpu_handle(1), None);
    factory.on_release_memory(critical());
    interface_graphite.store_data(KEY1, DATA1);
    interface_webgpu.store_data(KEY1, DATA1);
    assert_eq!(0, interface_graphite.find_key(KEY1));
    assert_eq!(0, interface_webgpu.find_key(KEY1));

    // A backend that is created after the release takes the critical limit.
    let interface_other_webgpu = factory.create_instance(webgpu_handle(3), None);
    interface_other_webgpu.store_data(KEY1, DATA1);
    assert_eq!(0, interface_other_webgpu.find_key(KEY1));

    factory.on_update_memory_limit(no_pressure());
    interface_graphite.store_data(KEY1, DATA1);
    interface_webgpu.store_data(KEY1, DATA1);
    interface_other_webgpu.store_data(KEY1, DATA1);
    assert_eq!(DATA1.len(), interface_graphite.find_key(KEY1));
    assert_eq!(DATA1.len(), interface_webgpu.find_key(KEY1));
    assert_eq!(DATA1.len(), interface_other_webgpu.find_key(KEY1));
}
