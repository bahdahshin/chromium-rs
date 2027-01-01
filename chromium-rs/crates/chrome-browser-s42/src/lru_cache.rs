// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::LRUCache<K, V>` from `base/containers/lru_cache.h`, for the keys and
//! values that this crate uses. No crate of the workspace has the container.
//!
//! The order is the one of the C++ class. [`LruCache::iter`] goes from the most
//! recently used entry to the least recently used one, which is the order that
//! `begin()` to `end()` has in C++. [`LruCache::put`] and [`LruCache::get`] make
//! an entry the most recently used one. [`LruCache::peek`] does not change the
//! order.
//!
//! ## Differences from the C++
//!
//! - The C++ class has a hash index and a linked list. This one is a deque with
//!   a linear search, which is slower for large caches. The largest cache of
//!   this crate has 150 entries.
//! - The memory consumer registration of the C++ class is not ported. It only
//!   affects the memory pressure limit, and no caller of this crate sets one.

use std::collections::VecDeque;

/// An LRU cache with a fixed maximum number of entries.
#[derive(Debug, Clone)]
pub struct LruCache<K, V> {
    max_size: usize,
    /// The most recently used entry is at the front.
    ordering: VecDeque<(K, V)>,
}

impl<K: PartialEq, V> LruCache<K, V> {
    /// `LRUCache(max_size)`.
    pub fn new(max_size: usize) -> Self {
        Self {
            max_size,
            ordering: VecDeque::new(),
        }
    }

    /// `size()`.
    pub fn len(&self) -> usize {
        self.ordering.len()
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.ordering.is_empty()
    }

    /// `max_size()`.
    pub fn max_size(&self) -> usize {
        self.max_size
    }

    /// `Put(key, value)`. An existing entry with the same key is replaced.
    /// The entry becomes the most recently used one. Least recently used
    /// entries are removed to make room. With a maximum of zero nothing is
    /// stored.
    pub fn put(&mut self, key: K, value: V) {
        self.erase(&key);
        if self.max_size == 0 {
            return;
        }
        while self.ordering.len() > self.max_size - 1 {
            self.ordering.pop_back();
        }
        self.ordering.push_front((key, value));
    }

    /// `Get(key)`. Returns the value and makes the entry the most recently
    /// used one.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let index = self.position(key)?;
        let entry = self.ordering.remove(index)?;
        self.ordering.push_front(entry);
        self.ordering.front().map(|(_, value)| value)
    }

    /// `Peek(key)`. Returns the value without changing the order.
    pub fn peek(&self, key: &K) -> Option<&V> {
        let index = self.position(key)?;
        self.ordering.get(index).map(|(_, value)| value)
    }

    /// `Erase(key)`: removes the entry with this key, and returns its value.
    pub fn erase(&mut self, key: &K) -> Option<V> {
        let index = self.position(key)?;
        self.ordering.remove(index).map(|(_, value)| value)
    }

    /// Keeps the entries for which `keep` returns true. The order of the
    /// others is kept.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        self.ordering.retain(|(key, value)| keep(key, value));
    }

    /// `Clear()`.
    pub fn clear(&mut self) {
        self.ordering.clear();
    }

    /// The entries from the most recently used to the least recently used.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.ordering.iter().map(|(key, value)| (key, value))
    }

    fn position(&self, key: &K) -> Option<usize> {
        self.ordering.iter().position(|(k, _)| k == key)
    }
}
