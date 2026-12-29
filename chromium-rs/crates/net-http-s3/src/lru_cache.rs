// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base/containers/lru_cache.h` and `lru_cache_internal.h` that
//! `net/http/broken_alternative_services.cc` uses: a map with a recency order,
//! a maximum size and automatic eviction of the least recent entry.
//!
//! This is `base::LRUCache<K, V>` (`std::map` index, `std::list` order). It is
//! private to this crate because no crate ports `base/containers` yet. The
//! memory-consumer registration of the C++ (behind `kLRUCacheMemoryConsumer`)
//! is not ported: the maximum size is always the baseline size here.
//!
//! Order: `iter` goes from the most recent entry (the C++ `begin()`) to the
//! least recent (`end()`), and `iter_back_to_front` goes the other way.

use std::collections::BTreeMap;

/// `base::LRUCache<K, V>`.
#[derive(Debug, Clone)]
pub struct LruCache<K: Ord + Clone, V> {
    /// Entries by recency stamp. A larger stamp is more recent.
    entries: BTreeMap<u64, (K, V)>,
    /// Stamp of each key.
    index: BTreeMap<K, u64>,
    /// The stamp that the next entry to become most recent gets.
    next_stamp: u64,
    /// `None` is `NO_AUTO_EVICT`: the size is not limited.
    max_size: Option<usize>,
}

impl<K: Ord + Clone, V> LruCache<K, V> {
    /// `LRUCacheBase(std::optional<size_type> max_size)`.
    pub fn new(max_size: Option<usize>) -> Self {
        Self {
            entries: BTreeMap::new(),
            index: BTreeMap::new(),
            next_stamp: 0,
            max_size,
        }
    }

    /// `max_size()`. `None` when the size is not limited.
    pub fn max_size(&self) -> Option<usize> {
        self.max_size
    }

    /// `UpdateMaxSize(new_max_size)`: sets the limit and evicts down to it.
    pub fn update_max_size(&mut self, new_max_size: usize) {
        self.max_size = Some(new_max_size);
        if let Some(max) = self.max_size {
            self.shrink_to_size(max);
        }
    }

    fn stamp_front(&mut self) -> u64 {
        let stamp = self.next_stamp;
        self.next_stamp += 1;
        stamp
    }

    /// `Put(value)`. An existing entry with the key is removed first. When the
    /// size is limited, the least recent entries are evicted to make room. A
    /// cache with a maximum size of zero stores nothing. Returns whether the
    /// value was stored.
    pub fn put(&mut self, key: K, value: V) -> bool {
        if let Some(stamp) = self.index.remove(&key) {
            self.entries.remove(&stamp);
        }
        if let Some(max) = self.max_size {
            if max == 0 {
                return false;
            }
            self.shrink_to_size(max - 1);
        }
        let stamp = self.stamp_front();
        self.index.insert(key.clone(), stamp);
        self.entries.insert(stamp, (key, value));
        true
    }

    /// `Get(key)`: finds the entry and makes it the most recent one. `None` if
    /// there is no entry.
    pub fn get(&mut self, key: &K) -> Option<&mut V> {
        let old_stamp = *self.index.get(key)?;
        let (k, v) = self.entries.remove(&old_stamp)?;
        let stamp = self.stamp_front();
        self.index.insert(k.clone(), stamp);
        self.entries.insert(stamp, (k, v));
        self.entries.get_mut(&stamp).map(|(_, value)| value)
    }

    /// `Peek(key)`: finds the entry without changing the order.
    pub fn peek(&self, key: &K) -> Option<&V> {
        let stamp = self.index.get(key)?;
        self.entries.get(stamp).map(|(_, value)| value)
    }

    /// `Peek(key)` for a mutable value, without changing the order.
    pub fn peek_mut(&mut self, key: &K) -> Option<&mut V> {
        let stamp = self.index.get(key)?;
        self.entries.get_mut(stamp).map(|(_, value)| value)
    }

    /// `Erase(pos)` for the entry with `key`. Returns the removed entry.
    pub fn erase(&mut self, key: &K) -> Option<(K, V)> {
        let stamp = self.index.remove(key)?;
        self.entries.remove(&stamp)
    }

    /// `ShrinkToSize(new_size)`: removes the least recent entries until
    /// `new_size` entries are left.
    pub fn shrink_to_size(&mut self, new_size: usize) {
        while self.entries.len() > new_size {
            let Some((_, (key, _))) = self.entries.pop_first() else {
                break;
            };
            self.index.remove(&key);
        }
    }

    /// `Clear()`.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }

    /// `size()`.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// True if an entry has `key`. Does not change the order.
    pub fn contains_key(&self, key: &K) -> bool {
        self.index.contains_key(key)
    }

    /// Entries from the most recent to the least recent.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.values().rev().map(|(k, v)| (k, v))
    }

    /// Entries from the least recent to the most recent (`std::views::reverse`).
    pub fn iter_back_to_front(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.values().map(|(k, v)| (k, v))
    }

    /// `Swap(other)`: exchanges the entries, the order and the maximum size.
    pub fn swap(&mut self, other: &mut Self) {
        std::mem::swap(self, other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(cache: &LruCache<i32, i32>) -> Vec<i32> {
        cache.iter().map(|(k, _)| *k).collect()
    }

    #[test]
    fn put_puts_the_newest_first_and_evicts_the_least_recent() {
        let mut cache = LruCache::new(Some(2));
        cache.put(1, 10);
        cache.put(2, 20);
        assert_eq!(vec![2, 1], keys(&cache));
        cache.put(3, 30);
        assert_eq!(vec![3, 2], keys(&cache));
        assert!(!cache.contains_key(&1));
    }

    #[test]
    fn put_of_an_existing_key_replaces_it_and_moves_it_to_the_front() {
        let mut cache = LruCache::new(Some(3));
        cache.put(1, 10);
        cache.put(2, 20);
        cache.put(1, 11);
        assert_eq!(vec![1, 2], keys(&cache));
        assert_eq!(Some(&11), cache.peek(&1));
        assert_eq!(2, cache.len());
    }

    #[test]
    fn get_moves_to_the_front_and_peek_does_not() {
        let mut cache = LruCache::new(None);
        cache.put(1, 10);
        cache.put(2, 20);
        assert_eq!(None, cache.get(&5).map(|v| *v));
        assert_eq!(Some(&10), cache.peek(&1));
        assert_eq!(vec![2, 1], keys(&cache));
        assert_eq!(Some(10), cache.get(&1).map(|v| *v));
        assert_eq!(vec![1, 2], keys(&cache));
    }

    #[test]
    fn zero_maximum_size_stores_nothing() {
        let mut cache = LruCache::new(Some(0));
        assert!(!cache.put(1, 10));
        assert!(cache.is_empty());
    }

    #[test]
    fn unlimited_size_never_evicts() {
        let mut cache = LruCache::new(None);
        for i in 0..100 {
            cache.put(i, i);
        }
        assert_eq!(100, cache.len());
        assert_eq!(None, cache.max_size());
    }

    #[test]
    fn update_max_size_shrinks_from_the_back() {
        let mut cache = LruCache::new(None);
        for i in 0..5 {
            cache.put(i, i);
        }
        cache.update_max_size(2);
        assert_eq!(vec![4, 3], keys(&cache));
        assert_eq!(Some(2), cache.max_size());
    }

    #[test]
    fn swap_exchanges_the_size_limits_too() {
        let mut a: LruCache<i32, i32> = LruCache::new(Some(1));
        let mut b: LruCache<i32, i32> = LruCache::new(Some(5));
        a.put(1, 1);
        b.put(2, 2);
        a.swap(&mut b);
        assert_eq!(Some(5), a.max_size());
        assert_eq!(Some(1), b.max_size());
        assert_eq!(vec![2], keys(&a));
        assert_eq!(vec![1], keys(&b));
    }
}
