// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A small least-recently-used cache, as `base::LRUCache` is used by
//! `FtlSignalStrategy::Core`.
//!
//! The newest entry is first. [`LruCache::put`] and [`LruCache::get`] move an
//! entry to the front, [`LruCache::peek`] does not. When a new key is put into
//! a full cache, the entry at the back is removed. Iteration goes from the
//! front (newest) to the back, as the C++ `LRUCache` iterates.

/// The least-recently-used cache of `base::LRUCache<K, V>`.
#[derive(Clone, Debug)]
pub struct LruCache<K, V> {
    /// Entries, the newest first.
    entries: Vec<(K, V)>,
    max_size: usize,
}

impl<K: PartialEq, V> LruCache<K, V> {
    /// An empty cache that keeps at most `max_size` entries.
    pub fn new(max_size: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_size,
        }
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Adds `value` under `key`, or replaces the value of an existing key. The
    /// entry becomes the newest. A new key in a full cache evicts the oldest.
    pub fn put(&mut self, key: K, value: V) {
        if let Some(index) = self.position(&key) {
            self.entries.remove(index);
        } else if self.max_size > 0 && self.entries.len() >= self.max_size {
            self.entries.pop();
        }
        if self.max_size > 0 {
            self.entries.insert(0, (key, value));
        }
    }

    /// Returns the value of `key` and makes the entry the newest.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let index = self.position(key)?;
        let entry = self.entries.remove(index);
        self.entries.insert(0, entry);
        self.entries.first().map(|(_, value)| value)
    }

    /// Returns the value of `key` without changing the order.
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.position(key).map(|index| &self.entries[index].1)
    }

    /// Removes the entry of `key`. Returns whether there was one.
    pub fn erase(&mut self, key: &K) -> bool {
        match self.position(key) {
            Some(index) => {
                self.entries.remove(index);
                true
            }
            None => false,
        }
    }

    /// Removes every entry.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// The entries, from the newest to the oldest.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    /// Keeps the entries for which `keep` returns true, in order.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        self.entries.retain(|(key, value)| keep(key, value));
    }

    fn position(&self, key: &K) -> Option<usize> {
        self.entries
            .iter()
            .position(|(candidate, _)| candidate == key)
    }
}

#[cfg(test)]
mod tests {
    use super::LruCache;

    #[test]
    fn put_evicts_the_oldest_and_get_moves_to_front() {
        let mut cache = LruCache::new(2);
        cache.put(1, "a");
        cache.put(2, "b");
        assert_eq!(cache.get(&1), Some(&"a"));
        cache.put(3, "c");
        assert_eq!(cache.peek(&2), None);
        assert_eq!(
            cache.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            vec![3, 1]
        );
    }

    #[test]
    fn put_of_existing_key_replaces_and_moves_to_front() {
        let mut cache = LruCache::new(3);
        cache.put(1, "a");
        cache.put(2, "b");
        cache.put(1, "z");
        assert_eq!(cache.len(), 2);
        assert_eq!(
            cache.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>(),
            vec![(1, "z"), (2, "b")]
        );
    }
}
