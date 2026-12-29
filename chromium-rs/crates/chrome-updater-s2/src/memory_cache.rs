// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of gpu/command_buffer/service/memory_cache.h and .cc.
//!
//! `MemoryCache` is a size-limited key/value cache with least-recently-used
//! eviction. Keys and values are byte strings. Entries are shared with `Arc`,
//! so an entry that has been evicted stays valid for the holders that still
//! have it.
//!
//! The C++ class keeps its LRU order in an intrusive list. Here each entry has
//! a sequence number. The LRU map is keyed by that number, so the first entry
//! is the least recently used one, and `Find` gives an entry a new number.
//!
//! Differences from the C++:
//! - Tracing (`TRACE_EVENT0` on a cache hit, and the trace event name passed
//!   to the constructor) is not ported.
//! - `ShouldUseStatefulMemoryPressure(kGpuChannelManagerMemoryConsumerName)`
//!   reads a feature of `base/memory_coordinator`, which no crate has. The
//!   caller passes its result to [`MemoryCache::new`] instead. The C++ asks
//!   each time.
//! - `OnMemoryDump` writes into a [`ProcessMemoryDump`] trait, because
//!   `base::trace_event::ProcessMemoryDump` is in no crate.
//! - `base::HeapArray` is a `Box<[u8]>`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chromium_base::feature::FeatureList;
use gpu_command_buffer_s14::service_utils::{
    update_shader_cache_size_on_memory_limit, MemoryLimit,
};

/// `MemoryAllocatorDump::kNameSize`.
pub const MEMORY_ALLOCATOR_DUMP_NAME_SIZE: &str = "size";
/// `MemoryAllocatorDump::kNameObjectCount`.
pub const MEMORY_ALLOCATOR_DUMP_NAME_OBJECT_COUNT: &str = "object_count";
/// `MemoryAllocatorDump::kUnitsBytes`.
pub const MEMORY_ALLOCATOR_DUMP_UNITS_BYTES: &str = "bytes";
/// `MemoryAllocatorDump::kUnitsObjects`.
pub const MEMORY_ALLOCATOR_DUMP_UNITS_OBJECTS: &str = "objects";

/// `base::trace_event::ProcessMemoryDump`, as far as the cache needs it.
pub trait ProcessMemoryDump {
    /// `pmd->CreateAllocatorDump(dump_name)`, then
    /// `dump->AddScalar(name, units, value)`.
    fn add_scalar(&mut self, dump_name: &str, name: &str, units: &str, value: u64);
}

/// `gpu::MemoryCacheEntry`: a key and its data, with the size of each.
#[derive(Debug)]
pub struct MemoryCacheEntry {
    key: Box<[u8]>,
    data: Box<[u8]>,
}

impl MemoryCacheEntry {
    /// `MemoryCacheEntry(std::string_view key, base::span<const uint8_t> data)`.
    /// The data is copied.
    pub fn new(key: &[u8], data: &[u8]) -> Self {
        Self {
            key: key.into(),
            data: data.into(),
        }
    }

    /// `MemoryCacheEntry(std::string_view key, base::HeapArray<uint8_t> data)`.
    /// The data is taken, not copied.
    pub fn from_heap(key: &[u8], data: Box<[u8]>) -> Self {
        Self {
            key: key.into(),
            data,
        }
    }

    /// `Key()`.
    pub fn key(&self) -> &[u8] {
        &self.key
    }

    /// `TotalSize()`: the key length plus the data length.
    pub fn total_size(&self) -> usize {
        self.key.len() + self.data.len()
    }

    /// `DataSize()`.
    pub fn data_size(&self) -> usize {
        self.data.len()
    }

    /// `Data()`.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// `ReadData(value_out, value_size)`.
    ///
    /// `None` is the "peek" call (C++ `value_out == nullptr && value_size ==
    /// 0`): it returns the data size and copies nothing. For `Some(out)`, if
    /// `out` is smaller than the data, nothing is copied and 0 is returned.
    /// Otherwise the data is copied into `out` and its size is returned.
    pub fn read_data(&self, value_out: Option<&mut [u8]>) -> usize {
        let Some(out) = value_out else {
            return self.data_size();
        };
        // If the buffer is smaller than the data, return 0. This prevents a
        // write past the end of the buffer.
        match out.get_mut(..self.data.len()) {
            Some(dst) => {
                dst.copy_from_slice(&self.data);
                self.data_size()
            }
            None => 0,
        }
    }
}

/// One entry of the map, with its place in the LRU order.
#[derive(Debug)]
struct Slot {
    entry: Arc<MemoryCacheEntry>,
    seq: u64,
}

#[derive(Debug, Default)]
struct State {
    /// `entries_`: keyed by the entry's key.
    entries: BTreeMap<Box<[u8]>, Slot>,
    /// `lru_`: sequence number to key. The first item is the least recently
    /// used entry.
    lru: BTreeMap<u64, Box<[u8]>>,
    next_seq: u64,
    /// `size_limit_`.
    size_limit: usize,
    /// `current_size_`: the sum of `TotalSize()` of the entries.
    current_size: usize,
}

/// `gpu::MemoryCache`.
#[derive(Debug)]
pub struct MemoryCache {
    state: Mutex<State>,
    /// `max_size_`.
    max_size: usize,
    /// The result of `ShouldUseStatefulMemoryPressure()` for the GPU channel
    /// manager.
    should_use_stateful_memory_pressure: bool,
}

impl MemoryCache {
    /// `MemoryCache(size_t max_size, std::string_view cache_hit_trace_event)`.
    /// The trace event name is not ported.
    pub fn new(max_size: usize, should_use_stateful_memory_pressure: bool) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                size_limit: max_size,
                ..State::default()
            }),
            max_size,
            should_use_stateful_memory_pressure,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `Find(key)`: returns the entry, and marks it as the most recently used.
    pub fn find(&self, key: &[u8]) -> Option<Arc<MemoryCacheEntry>> {
        let mut guard = self.lock();
        let state = &mut *guard;
        let next = state.next_seq;
        let slot = state.entries.get_mut(key)?;
        let old_seq = slot.seq;
        slot.seq = next;
        let entry = Arc::clone(&slot.entry);
        if let Some(key_box) = state.lru.remove(&old_seq) {
            state.lru.insert(next, key_box);
        }
        state.next_seq = next.wrapping_add(1);
        Some(entry)
    }

    /// `Store(key, base::span<const uint8_t> data)`: the data is copied.
    /// Returns `None` if the entry does not fit. The old entry with the same
    /// key is evicted first, even then.
    pub fn store(&self, key: &[u8], data: &[u8]) -> Option<Arc<MemoryCacheEntry>> {
        self.store_entry(key, key.len() + data.len(), || {
            MemoryCacheEntry::new(key, data)
        })
    }

    /// `Store(key, base::HeapArray<uint8_t> data)`: the data is taken.
    pub fn store_heap(&self, key: &[u8], data: Box<[u8]>) -> Option<Arc<MemoryCacheEntry>> {
        let total = key.len() + data.len();
        self.store_entry(key, total, || MemoryCacheEntry::from_heap(key, data))
    }

    /// `total_size` is `key.size() + data.size()`, as the C++ passes it to
    /// `CanFitMemoryCacheEntry`.
    fn store_entry(
        &self,
        key: &[u8],
        total_size: usize,
        make_entry: impl FnOnce() -> MemoryCacheEntry,
    ) -> Option<Arc<MemoryCacheEntry>> {
        let mut guard = self.lock();
        let state = &mut *guard;
        evict_key(state, key);
        if !self.can_fit_memory_cache_entry(state, total_size) {
            return None;
        }
        let entry = Arc::new(make_entry());
        insert_entry(state, Arc::clone(&entry));
        Some(entry)
    }

    /// `OnUpdateMemoryLimit(memory_limit)`. Does nothing unless the stateful
    /// memory pressure is used. Then it sets the limit without evicting
    /// anything: the limit is at least the current size.
    pub fn on_update_memory_limit(&self, memory_limit: MemoryLimit, features: &FeatureList) {
        let mut state = self.lock();
        if self.should_use_stateful_memory_pressure {
            let target_limit =
                update_shader_cache_size_on_memory_limit(self.max_size, memory_limit, features);
            // Ensure no memory is released during OnUpdateMemoryLimit.
            state.size_limit = state.current_size.max(target_limit);
        }
    }

    /// `OnReleaseMemory(memory_limit)`: evicts the least recently used
    /// entries until the size is at most the target limit.
    pub fn on_release_memory(&self, memory_limit: MemoryLimit, features: &FeatureList) {
        let mut state = self.lock();
        if self.should_use_stateful_memory_pressure {
            // The limit is set here, before the eviction. It is not clamped to
            // the current size as in OnUpdateMemoryLimit.
            state.size_limit =
                update_shader_cache_size_on_memory_limit(self.max_size, memory_limit, features);
            while state.current_size > state.size_limit {
                if !evict_head(&mut state) {
                    break;
                }
            }
            return;
        }

        let new_limit =
            update_shader_cache_size_on_memory_limit(self.max_size, memory_limit, features);
        while state.current_size > new_limit {
            if !evict_head(&mut state) {
                break;
            }
        }
    }

    /// `OnMemoryDump(dump_name, pmd)`: the size in bytes and the number of
    /// entries.
    pub fn on_memory_dump(&self, dump_name: &str, pmd: &mut dyn ProcessMemoryDump) {
        let state = self.lock();
        pmd.add_scalar(
            dump_name,
            MEMORY_ALLOCATOR_DUMP_NAME_SIZE,
            MEMORY_ALLOCATOR_DUMP_UNITS_BYTES,
            state.current_size as u64,
        );
        pmd.add_scalar(
            dump_name,
            MEMORY_ALLOCATOR_DUMP_NAME_OBJECT_COUNT,
            MEMORY_ALLOCATOR_DUMP_UNITS_OBJECTS,
            state.entries.len() as u64,
        );
    }

    /// `ForEach(fn)`: calls `f` for each entry, from the least recently used
    /// one. The lock is held while `f` runs, so `f` must not call the cache.
    pub fn for_each(&self, mut f: impl FnMut(&MemoryCacheEntry)) {
        let state = self.lock();
        for key in state.lru.values() {
            if let Some(slot) = state.entries.get(key) {
                f(&slot.entry);
            }
        }
    }

    /// `CanFitMemoryCacheEntry(data_size)`. The parameter is the key size plus
    /// the data size, as in the C++.
    fn can_fit_memory_cache_entry(&self, state: &State, total_size: usize) -> bool {
        // Nothing to do if nothing is stored.
        if total_size == 0 {
            return false;
        }
        // An entry that is not smaller than the limit cannot be stored.
        total_size < state.size_limit
    }
}

/// `EvictEntry(std::string_view key)`: removes the entry with that key, if any.
fn evict_key(state: &mut State, key: &[u8]) {
    if let Some(slot) = state.entries.remove(key) {
        // The LRU entry is removed first, and then the size is updated.
        state.lru.remove(&slot.seq);
        state.current_size -= slot.entry.total_size();
    }
}

/// `EvictEntry(lru_.head()->value())`: removes the least recently used entry.
/// Returns false if there is none.
fn evict_head(state: &mut State) -> bool {
    let Some((_, key)) = state.lru.first_key_value() else {
        return false;
    };
    let key = key.clone();
    evict_key(state, &key);
    true
}

/// `InsertEntry(entry)`: evicts the least recently used entries until the new
/// entry fits, and then adds it as the most recently used one.
fn insert_entry(state: &mut State, entry: Arc<MemoryCacheEntry>) {
    let total = entry.total_size();
    while state.current_size.saturating_add(total) > state.size_limit {
        if !evict_head(state) {
            break;
        }
    }

    state.current_size += total;
    let seq = state.next_seq;
    state.next_seq = seq.wrapping_add(1);
    let key: Box<[u8]> = entry.key().into();
    state.lru.insert(seq, key.clone());
    let previous = state.entries.insert(key, Slot { entry, seq });
    debug_assert!(previous.is_none(), "MemoryCache::InsertEntry: key exists");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn features() -> FeatureList {
        FeatureList::default()
    }

    #[test]
    fn entry_read_data_peek_and_bounds() {
        let entry = MemoryCacheEntry::new(b"key", &[1, 2, 3]);
        assert_eq!(entry.key(), b"key");
        assert_eq!(entry.total_size(), 6);
        assert_eq!(entry.data_size(), 3);
        // Peek: only the size is returned.
        assert_eq!(entry.read_data(None), 3);
        // A buffer that is too small gets nothing and the result is 0.
        let mut small = [9u8; 2];
        assert_eq!(entry.read_data(Some(&mut small)), 0);
        assert_eq!(small, [9, 9]);
        // A buffer of the right size gets the data.
        let mut buf = [0u8; 3];
        assert_eq!(entry.read_data(Some(&mut buf)), 3);
        assert_eq!(buf, [1, 2, 3]);
        // A larger buffer gets the data at its start, and the rest is kept.
        let mut big = [7u8; 5];
        assert_eq!(entry.read_data(Some(&mut big)), 3);
        assert_eq!(big, [1, 2, 3, 7, 7]);
    }

    #[test]
    fn store_and_find() {
        let cache = MemoryCache::new(100, false);
        assert!(cache.find(b"a").is_none());
        let e = cache.store(b"a", &[1, 2]).expect("fits");
        assert_eq!(e.data(), &[1, 2]);
        let found = cache.find(b"a").expect("stored");
        assert_eq!(found.data(), &[1, 2]);
        // An empty entry (key and data both empty) cannot be stored.
        assert!(cache.store(b"", &[]).is_none());
    }

    #[test]
    fn entry_not_smaller_than_limit_is_refused() {
        let cache = MemoryCache::new(5, false);
        // Key length 2 plus data length 3 is 5, which is not below the limit.
        assert!(cache.store(b"ab", &[0, 0, 0]).is_none());
        assert!(cache.store(b"ab", &[0, 0]).is_some());
    }

    #[test]
    fn oldest_entry_is_evicted_and_find_refreshes() {
        // Each entry takes 2 + 1 = 3 bytes, and the limit is 9.
        let cache = MemoryCache::new(9, false);
        cache.store(b"aa", &[1]).expect("a");
        cache.store(b"bb", &[2]).expect("b");
        cache.store(b"cc", &[3]).expect("c");
        // Using "aa" makes "bb" the least recently used one.
        assert!(cache.find(b"aa").is_some());
        cache.store(b"dd", &[4]).expect("d");
        assert!(cache.find(b"bb").is_none());
        assert!(cache.find(b"aa").is_some());
        assert!(cache.find(b"cc").is_some());
        assert!(cache.find(b"dd").is_some());
    }

    #[test]
    fn store_with_same_key_replaces_the_entry() {
        let cache = MemoryCache::new(100, false);
        cache.store(b"k", &[1]).expect("first");
        cache
            .store_heap(b"k", vec![2, 2].into_boxed_slice())
            .expect("second");
        let found = cache.find(b"k").expect("stored");
        assert_eq!(found.data(), &[2, 2]);
        let mut count = 0;
        cache.for_each(|_| count += 1);
        assert_eq!(count, 1);
    }

    #[test]
    fn release_memory_evicts_down_to_the_limit() {
        // Limit 100 bytes; four entries of 2 + 10 = 12 bytes each.
        let cache = MemoryCache::new(100, false);
        for k in [b"k1", b"k2", b"k3", b"k4"] {
            cache.store(k, &[0u8; 10]).expect("fits");
        }
        // Full memory limit keeps everything.
        cache.on_release_memory(MemoryLimit::no_pressure_threshold(), &features());
        let mut count = 0;
        cache.for_each(|_| count += 1);
        assert_eq!(count, 4);
        // A limit at 50 percent is 50 bytes, so the oldest entries go.
        cache.on_release_memory(MemoryLimit::moderate_pressure_threshold(), &features());
        let mut keys = Vec::new();
        cache.for_each(|e| keys.push(e.key().to_vec()));
        assert_eq!(keys, vec![b"k3".to_vec(), b"k4".to_vec()]);
    }

    #[test]
    fn memory_dump_reports_size_and_count() {
        #[derive(Default)]
        struct Dump(Vec<(String, String, String, u64)>);
        impl ProcessMemoryDump for Dump {
            fn add_scalar(&mut self, dump_name: &str, name: &str, units: &str, value: u64) {
                self.0
                    .push((dump_name.into(), name.into(), units.into(), value));
            }
        }
        let cache = MemoryCache::new(100, false);
        cache.store(b"ab", &[0, 0, 0]).expect("fits");
        let mut dump = Dump::default();
        cache.on_memory_dump("shader", &mut dump);
        assert_eq!(dump.0[0].1, "size");
        assert_eq!(dump.0[0].2, "bytes");
        assert_eq!(dump.0[0].3, 5);
        assert_eq!(dump.0[1].1, "object_count");
        assert_eq!(dump.0[1].2, "objects");
        assert_eq!(dump.0[1].3, 1);
    }
}
