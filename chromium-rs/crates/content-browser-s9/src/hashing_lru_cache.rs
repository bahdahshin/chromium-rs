// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `base/containers/hashing_lru_cache.h`: a cache of at most `max_size`
//! entries that evicts the least recently used one.
//!
//! `put` and `get` make an entry the most recently used one. `peek` does not.
//! A `max_size` of 0 stores nothing.

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

/// A least-recently-used cache. Each entry has the number of its last access,
/// and a map from that number to the key keeps the eviction order.
#[derive(Debug)]
pub struct HashingLruCache<K: Eq + Hash + Clone, V> {
    max_size: usize,
    next_access: u64,
    entries: HashMap<K, (V, u64)>,
    by_access: BTreeMap<u64, K>,
}

impl<K: Eq + Hash + Clone, V> HashingLruCache<K, V> {
    /// A cache that holds at most `max_size` entries.
    pub fn new(max_size: usize) -> Self {
        Self {
            max_size,
            next_access: 0,
            entries: HashMap::new(),
            by_access: BTreeMap::new(),
        }
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True if there are no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn take_access(&mut self) -> u64 {
        let access = self.next_access;
        self.next_access += 1;
        access
    }

    /// Stores `value` under `key` as the most recently used entry. An existing
    /// entry for `key` is replaced. The least recently used entries are evicted
    /// so that at most `max_size` entries stay.
    pub fn put(&mut self, key: K, value: V) {
        if self.max_size == 0 {
            return;
        }
        let access = self.take_access();
        if let Some((_, old_access)) = self.entries.get(&key) {
            self.by_access.remove(old_access);
        }
        self.by_access.insert(access, key.clone());
        self.entries.insert(key, (value, access));
        while self.entries.len() > self.max_size {
            let Some((_, oldest)) = self.by_access.pop_first() else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    /// Returns the value for `key` and makes it the most recently used entry.
    pub fn get(&mut self, key: &K) -> Option<&mut V> {
        let access = self.take_access();
        let (_, old_access) = self.entries.get(key)?;
        let old_access = *old_access;
        self.by_access.remove(&old_access);
        self.by_access.insert(access, key.clone());
        let entry = self.entries.get_mut(key)?;
        entry.1 = access;
        Some(&mut entry.0)
    }

    /// Returns the value for `key` without changing the order.
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|(value, _)| value)
    }

    /// Removes `key`. Returns true if it was there.
    pub fn erase(&mut self, key: &K) -> bool {
        match self.entries.remove(key) {
            Some((_, access)) => {
                self.by_access.remove(&access);
                true
            }
            None => false,
        }
    }

    /// Keeps only the entries for which `keep` returns true.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        let by_access = &mut self.by_access;
        self.entries.retain(|key, (value, access)| {
            let kept = keep(key, value);
            if !kept {
                by_access.remove(access);
            }
            kept
        });
    }

    /// Removes all entries.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.by_access.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used() {
        let mut cache = HashingLruCache::new(2);
        cache.put(1, "a");
        cache.put(2, "b");
        assert_eq!(cache.get(&1).copied(), Some("a"));
        cache.put(3, "c");
        assert_eq!(cache.len(), 2);
        assert!(cache.peek(&2).is_none());
        assert_eq!(cache.peek(&1), Some(&"a"));
        assert_eq!(cache.peek(&3), Some(&"c"));
    }

    #[test]
    fn peek_keeps_order_and_put_replaces() {
        let mut cache = HashingLruCache::new(2);
        cache.put(1, "a");
        cache.put(2, "b");
        assert_eq!(cache.peek(&1), Some(&"a"));
        cache.put(3, "c");
        assert!(cache.peek(&1).is_none());
        cache.put(2, "B");
        assert_eq!(cache.peek(&2), Some(&"B"));
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn zero_size_stores_nothing() {
        let mut cache = HashingLruCache::new(0);
        cache.put(1, "a");
        assert!(cache.is_empty());
    }

    #[test]
    fn erase_retain_and_clear() {
        let mut cache = HashingLruCache::new(5);
        for i in 0..4 {
            cache.put(i, i * 10);
        }
        assert!(cache.erase(&0));
        assert!(!cache.erase(&0));
        cache.retain(|key, _| key % 2 == 1);
        assert_eq!(cache.len(), 2);
        cache.clear();
        assert!(cache.is_empty());
    }
}
