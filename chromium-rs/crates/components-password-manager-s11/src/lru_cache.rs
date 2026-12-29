// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A least recently used cache, for the `base::LRUCache` of
//! `base/containers/lru_cache.h` that `password_requirements_service.h` uses.
//!
//! The `net-http-s3` crate has the same structure, but its module is private.
//! This module is a small stand-in with the operations that the port uses:
//! `Get` moves the entry to the front, `Put` replaces or inserts it at the
//! front and evicts the entry at the back when the size exceeds the maximum,
//! and `Clear` removes everything. Keys are ordered with `Ord`, as the C++
//! `std::less` of the key type is.

use std::collections::BTreeMap;

pub(crate) struct LruCache<K: Ord + Clone, V> {
    max_size: usize,
    /// Increases on every access. The entry with the smallest stamp is the
    /// least recently used one.
    tick: u64,
    entries: BTreeMap<K, (u64, V)>,
}

impl<K: Ord + Clone, V> LruCache<K, V> {
    /// Creates an empty cache that holds at most `max_size` entries.
    pub(crate) fn new(max_size: usize) -> Self {
        Self {
            max_size,
            tick: 0,
            entries: BTreeMap::new(),
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    /// `Get`: returns the value for `key` and makes it the most recently used
    /// entry, or returns `None`.
    pub(crate) fn get(&mut self, key: &K) -> Option<&mut V> {
        let stamp = self.next_tick();
        let entry = self.entries.get_mut(key)?;
        entry.0 = stamp;
        Some(&mut entry.1)
    }

    /// `Put`: stores `value` for `key` as the most recently used entry, and
    /// evicts the least recently used entries while the cache is too big.
    pub(crate) fn put(&mut self, key: K, value: V) {
        let stamp = self.next_tick();
        self.entries.insert(key, (stamp, value));
        while self.entries.len() > self.max_size {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, (stamp, _))| *stamp)
                .map(|(key, _)| key.clone());
            match oldest {
                Some(key) => {
                    self.entries.remove(&key);
                }
                None => break,
            }
        }
    }

    /// `Clear`: removes every entry.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    /// `size`: the number of entries.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// `end()` comparison: whether `key` is in the cache, without changing the
    /// order of use.
    #[cfg(test)]
    pub(crate) fn contains_key(&self, key: &K) -> bool {
        self.entries.contains_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used() {
        let mut cache = LruCache::new(2);
        cache.put(1, "a");
        cache.put(2, "b");
        assert_eq!(Some(&mut "a"), cache.get(&1));
        cache.put(3, "c");
        assert!(cache.contains_key(&1));
        assert!(!cache.contains_key(&2));
        assert!(cache.contains_key(&3));
        assert_eq!(2, cache.len());
    }

    #[test]
    fn put_replaces_existing_value_without_eviction() {
        let mut cache = LruCache::new(2);
        cache.put(1, "a");
        cache.put(2, "b");
        cache.put(1, "x");
        assert_eq!(2, cache.len());
        assert_eq!(Some(&mut "x"), cache.get(&1));
        assert_eq!(Some(&mut "b"), cache.get(&2));
    }

    #[test]
    fn clear_removes_everything() {
        let mut cache = LruCache::new(3);
        cache.put(1, 1);
        cache.clear();
        assert_eq!(0, cache.len());
        assert_eq!(None, cache.get(&1));
    }
}
