// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `gpu/command_buffer/service/gr_shader_cache_unittest.cc`.
//!
//! The C++ fixture enables `base::kStatefulMemoryPressure`, so every test here
//! builds the cache with the stateful memory pressure. The C++ memory consumer
//! registry notifies the cache synchronously: the tests call
//! [`GrShaderCache::on_update_memory_limit`] and [`GrShaderCache::on_release_memory`]
//! directly, in the same order.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use chromium_base::feature::FeatureList;
use gpu_command_buffer_s14::memory_limit::MemoryLimit;

use super::*;

const SHADER_KEY: &[u8] = b"key";
const SHADER: &[u8] = b"shader";
const CACHE_LIMIT: usize = 1024;
const CLIENT_ID: i32 = 3;

/// The disk cache of the fixture: the `StoreShader` calls.
type DiskCache = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

/// `GrShaderCacheTest`: the `GrShaderCache::Client` that records the disk writes.
struct RecordingClient {
    disk_cache: DiskCache,
}

impl Client for RecordingClient {
    fn store_shader(&mut self, key: &str, shader: &[u8]) {
        if let Ok(mut disk) = self.disk_cache.lock() {
            disk.insert(key.to_string(), shader.to_vec());
        }
    }
}

struct Fixture {
    disk_cache: DiskCache,
    cache: GrShaderCache,
}

impl Fixture {
    /// `GrShaderCacheTest()`: the cache with the stateful memory pressure.
    fn new() -> Self {
        Self::with_limit(CACHE_LIMIT)
    }

    fn with_limit(cache_limit: usize) -> Self {
        let disk_cache: DiskCache = Arc::new(Mutex::new(BTreeMap::new()));
        let cache = GrShaderCache::new(
            cache_limit,
            Box::new(RecordingClient {
                disk_cache: Arc::clone(&disk_cache),
            }),
            Box::new(NoHistograms),
            true,
            FeatureList::default(),
        );
        Self { disk_cache, cache }
    }

    fn disk_len(&self) -> usize {
        self.disk_cache.lock().map(|disk| disk.len()).unwrap_or(0)
    }
}

/// `SkData::MakeUninitialized(size)`: the bytes of a shader of this size.
fn uninitialized(size: usize) -> Vec<u8> {
    vec![0u8; size]
}

#[test]
fn does_not_cache_for_incognito() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    let incognito_client_id = 2;
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), incognito_client_id);
        assert_eq!(cache.load(SHADER_KEY), None);
        cache.store(SHADER_KEY, SHADER);
    }
    assert_eq!(fixture.disk_len(), 0);

    let regular_client_id = 3;
    cache.cache_client_id_on_disk(regular_client_id);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), regular_client_id);
        let cached_shader = cache.load(SHADER_KEY);
        assert!(cached_shader.is_some());
        assert_eq!(cached_shader.as_deref().map(Vec::as_slice), Some(SHADER));
    }
    assert_eq!(fixture.disk_len(), 1);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), regular_client_id);
        assert_eq!(cache.load(b"key2"), None);
        cache.store(b"key2", SHADER);
    }
    assert_eq!(fixture.disk_len(), 2);
}

#[test]
fn loaded_from_disk() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    cache.cache_client_id_on_disk(CLIENT_ID);
    cache.populate_cache(&base64_encode(SHADER_KEY), SHADER);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        let cached_shader = cache.load(SHADER_KEY);
        assert_eq!(cached_shader.as_deref().map(Vec::as_slice), Some(SHADER));
    }
    assert_eq!(fixture.disk_len(), 0);
}

#[test]
fn enforces_limits() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    cache.cache_client_id_on_disk(CLIENT_ID);
    let shader = uninitialized(CACHE_LIMIT);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        assert_eq!(cache.load(SHADER_KEY), None);
        cache.store(SHADER_KEY, &shader);
    }
    assert_eq!(cache.num_cache_entries(), 1);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        assert_eq!(cache.load(b"key2"), None);
        cache.store(b"key2", &shader);
    }
    assert_eq!(cache.num_cache_entries(), 1);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        assert_eq!(cache.load(b"key3"), None);
        cache.populate_cache(&base64_encode(b"key3"), &shader);
    }
    assert_eq!(cache.num_cache_entries(), 1);
}

#[test]
fn storing_same_entry() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    cache.cache_client_id_on_disk(CLIENT_ID);
    let shader = uninitialized(CACHE_LIMIT);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        assert_eq!(cache.load(SHADER_KEY), None);
        cache.store(SHADER_KEY, &shader);
    }
    assert_eq!(cache.num_cache_entries(), 1);
    assert_eq!(cache.curr_size_bytes_for_testing(), shader.len());

    let shader2 = uninitialized(CACHE_LIMIT / 2);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        assert!(cache.load(SHADER_KEY).is_some());
        cache.store(SHADER_KEY, &shader2);
    }
    assert_eq!(cache.num_cache_entries(), 1);
    assert_eq!(cache.curr_size_bytes_for_testing(), shader2.len());
}

#[test]
fn populate_from_disk_after_storing() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    cache.cache_client_id_on_disk(CLIENT_ID);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        assert_eq!(cache.load(SHADER_KEY), None);
        cache.store(SHADER_KEY, SHADER);
    }
    assert_eq!(cache.num_cache_entries(), 1);
    assert_eq!(cache.curr_size_bytes_for_testing(), SHADER.len());

    // The half of the shader from disk does not replace the stored version.
    cache.populate_cache(&base64_encode(SHADER_KEY), &SHADER[..SHADER.len() / 2]);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        let cached_shader = cache.load(SHADER_KEY);
        assert_eq!(cached_shader.as_deref().map(Vec::as_slice), Some(SHADER));
    }
    assert_eq!(fixture.disk_len(), 1);
}

#[test]
fn multiple_threads_using_same_cache() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    let new_client_id = 4;
    cache.cache_client_id_on_disk(CLIENT_ID);
    let _cache_use1 = ScopedCacheUse::new(Some(cache), CLIENT_ID);
    assert_eq!(cache.load(SHADER_KEY), None);
    cache.store(SHADER_KEY, SHADER);
    assert_eq!(cache.num_cache_entries(), 1);
    assert_eq!(cache.curr_size_bytes_for_testing(), SHADER.len());

    std::thread::scope(|scope| {
        scope.spawn(|| {
            let _cache_use2 = ScopedCacheUse::new(Some(cache), new_client_id);
            assert_eq!(cache.load(b"key2"), None);
            cache.store(b"key2", SHADER);
        });
    });
    assert_eq!(cache.num_cache_entries(), 2);
    assert_eq!(cache.curr_size_bytes_for_testing(), 2 * SHADER.len());
}

#[test]
fn memory_pressure() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    cache.cache_client_id_on_disk(CLIENT_ID);
    let entry_size = CACHE_LIMIT / 4;
    let shader = uninitialized(entry_size);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        for i in 0..4 {
            cache.store(format!("key{i}").as_bytes(), &shader);
        }
    }
    assert_eq!(cache.num_cache_entries(), 4);
    assert_eq!(cache.curr_size_bytes_for_testing(), CACHE_LIMIT);

    cache.on_update_memory_limit(MemoryLimit::from_percent(50));
    assert_eq!(cache.num_cache_entries(), 4);

    cache.on_release_memory(MemoryLimit::from_percent(50));
    assert_eq!(cache.num_cache_entries(), 1);
    assert_eq!(cache.curr_size_bytes_for_testing(), entry_size);

    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        cache.store(b"new_key", &shader);
    }
    assert_eq!(cache.num_cache_entries(), 1);

    cache.on_update_memory_limit(MemoryLimit::from_percent(0));
    cache.on_release_memory(MemoryLimit::from_percent(0));
    assert_eq!(cache.num_cache_entries(), 0);
    assert_eq!(cache.curr_size_bytes_for_testing(), 0);

    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        cache.store(b"new_key_critical", &shader);
    }
    assert_eq!(cache.num_cache_entries(), 0);

    cache.on_update_memory_limit(MemoryLimit::from_percent(100));
    cache.on_release_memory(MemoryLimit::from_percent(100));
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        for i in 0..4 {
            cache.store(format!("restore_key{i}").as_bytes(), &shader);
        }
    }
    assert_eq!(cache.num_cache_entries(), 4);
    assert_eq!(cache.curr_size_bytes_for_testing(), CACHE_LIMIT);
}

#[test]
fn stateful_memory_pressure() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    cache.cache_client_id_on_disk(CLIENT_ID);
    let entry_size = CACHE_LIMIT / 4;
    let shader = uninitialized(entry_size);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        for i in 0..4 {
            cache.store(format!("key{i}").as_bytes(), &shader);
        }
    }
    assert_eq!(cache.num_cache_entries(), 4);
    assert_eq!(cache.curr_size_bytes_for_testing(), CACHE_LIMIT);

    // The stateful update keeps the entries until the release.
    cache.on_update_memory_limit(MemoryLimit::from_percent(50));
    assert_eq!(cache.num_cache_entries(), 4);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        cache.store(b"new_key", &shader);
    }
    assert_eq!(cache.num_cache_entries(), 4);

    cache.on_release_memory(MemoryLimit::from_percent(50));
    assert_eq!(cache.num_cache_entries(), 1);
}

#[test]
fn clamp_memory_limit_above_100_percent() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    cache.cache_client_id_on_disk(CLIENT_ID);
    let entry_size = CACHE_LIMIT / 4;
    let shader = uninitialized(entry_size);
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        for i in 0..4 {
            cache.store(format!("key{i}").as_bytes(), &shader);
        }
    }
    assert_eq!(cache.num_cache_entries(), 4);
    assert_eq!(cache.curr_size_bytes_for_testing(), CACHE_LIMIT);

    cache.on_update_memory_limit(MemoryLimit::from_percent(150));
    {
        let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
        cache.store(b"new_key", &shader);
    }
    assert_eq!(cache.num_cache_entries(), 4);
}

#[test]
fn cache_data_equality_compares_only_the_data() {
    let data = CacheData::new(make_data(SHADER));
    let mut flags_differ = CacheData::new(make_data(SHADER));
    flags_differ.pending_disk_write = false;
    flags_differ.prefetched_but_not_read = true;
    assert!(data == flags_differ);
    assert!(data != CacheData::new(make_data(b"other")));
}

#[test]
fn make_string_and_make_data_copy_the_bytes() {
    let bytes: &[u8] = &[0, 255, 7];
    let data = make_data(bytes);
    assert_eq!(make_string(&data), bytes.to_vec());
    assert_eq!(*make_data(bytes), bytes.to_vec());
}

#[test]
fn populated_key_with_bytes_that_are_not_utf8_is_found() {
    let fixture = Fixture::new();
    let cache = &fixture.cache;
    cache.cache_client_id_on_disk(CLIENT_ID);
    let key: &[u8] = &[0, 255, 128];
    cache.populate_cache(&base64_encode(key), SHADER);
    let _cache_use = ScopedCacheUse::new(Some(cache), CLIENT_ID);
    assert_eq!(cache.load(key).as_deref().map(Vec::as_slice), Some(SHADER));
}

#[test]
fn cache_key_hash_depends_only_on_the_bytes() {
    let key = CacheKey {
        data: make_data(b"abc"),
    };
    let same = CacheKey {
        data: make_data(b"abc"),
    };
    let other = CacheKey {
        data: make_data(b"abd"),
    };
    assert_eq!(key, same);
    assert_eq!(CacheKeyHash.hash(&key), CacheKeyHash.hash(&same));
    assert_ne!(CacheKeyHash.hash(&key), CacheKeyHash.hash(&other));
}
