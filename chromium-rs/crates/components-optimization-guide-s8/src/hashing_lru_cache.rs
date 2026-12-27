// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A stand-in for `base::HashingLRUCache` (`base/containers/hashing_lru_cache.h`
//! and `lru_cache_internal.h`). That header is in no slice, so the part that
//! `HintCache` uses is written here.
//!
//! The behaviour that matters is the same as in C++:
//! - [`HashingLruCache::put`] replaces an entry with the same key, and evicts
//!   the least recently used entries so that the cache holds at most
//!   `max_size` entries. With a `max_size` of 0 nothing is stored, and `put`
//!   gives `None`, as C++ gives `end()`.
//! - [`HashingLruCache::get`] marks the entry as the most recently used.
//! - [`HashingLruCache::peek`] does not change the order.
//!
//! C++ keeps the order in a list. Here each entry records the number of the
//! access that last touched it, so `get` and `peek` take constant time. An
//! eviction looks for the oldest entry, which is linear in the cache size. The
//! caches of `HintCache` hold at most a few hundred entries.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;

/// A map with a size limit that evicts the least recently used entries.
pub(crate) struct HashingLruCache<K, V> {
    max_size: usize,
    /// The number of the last access. Each access gets the next number.
    last_access: u64,
    entries: HashMap<K, Slot<V>>,
}

/// An entry and the access that last touched it.
struct Slot<V> {
    value: V,
    last_access: u64,
}

impl<K: Eq + Hash + Clone, V> HashingLruCache<K, V> {
    /// A cache that holds at most `max_size` entries.
    pub(crate) fn new(max_size: usize) -> Self {
        Self {
            max_size,
            last_access: 0,
            entries: HashMap::new(),
        }
    }

    /// The number of the next access.
    fn next_access(&mut self) -> u64 {
        self.last_access = self.last_access.wrapping_add(1);
        self.last_access
    }

    /// Stores `value` under `key` as the most recently used entry. An existing
    /// entry with the same key is replaced. The least recently used entries
    /// are evicted first, so that the cache keeps at most `max_size` entries.
    /// Returns the stored value, or `None` if the cache has no room at all.
    pub(crate) fn put(&mut self, key: K, value: V) -> Option<&mut V> {
        self.entries.remove(&key);
        if self.max_size == 0 {
            return None;
        }
        self.shrink_to_size(self.max_size - 1);
        let last_access = self.next_access();
        let slot = self
            .entries
            .entry(key)
            .or_insert(Slot { value, last_access });
        Some(&mut slot.value)
    }

    /// Returns the value under `key` and marks it as the most recently used
    /// entry, or `None` if there is no such entry.
    pub(crate) fn get<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        let last_access = self.next_access();
        let slot = self.entries.get_mut(key)?;
        slot.last_access = last_access;
        Some(&mut slot.value)
    }

    /// Returns the value under `key` without changing the order, or `None` if
    /// there is no such entry.
    pub(crate) fn peek<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.entries.get(key).map(|slot| &slot.value)
    }

    /// Removes the entry under `key`. Returns whether there was one.
    pub(crate) fn erase<Q>(&mut self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.entries.remove(key).is_some()
    }

    /// Removes all entries.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    /// Removes the least recently used entries until at most `new_size` remain.
    fn shrink_to_size(&mut self, new_size: usize) {
        while self.entries.len() > new_size {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, slot)| slot.last_access)
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else {
                return;
            };
            self.entries.remove(&oldest);
        }
    }
}
