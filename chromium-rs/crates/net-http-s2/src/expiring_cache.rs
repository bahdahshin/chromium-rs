// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/expiring_cache.h`: a cache with a maximum number of
//! entries, where each entry expires at a given time.
//!
//! The C++ `std::map` is a `BTreeMap` here, so entries are kept in key order.
//! That order decides which entries are evicted when the cache is full.

use std::collections::btree_map::{self, BTreeMap};

/// Decides whether an expiration has not been reached: `ExpirationCompare`
/// in C++. `less(now, expiration)` is true while the entry is still valid.
pub trait ExpirationCompare<E> {
    /// True iff `lhs` is before `rhs`.
    fn less(&self, lhs: &E, rhs: &E) -> bool;
}

/// `std::less<ExpirationType>`, the usual expiration comparison.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StdLess;

impl<E: PartialOrd> ExpirationCompare<E> for StdLess {
    fn less(&self, lhs: &E, rhs: &E) -> bool {
        lhs < rhs
    }
}

/// Called when an entry is removed: `EvictionHandler` in C++. `on_get` is
/// true when the entry was found expired by a [`ExpiringCache::get`] call, and
/// false when it was removed by [`ExpiringCache::put`] to make room.
pub trait EvictionHandler<K, V, E> {
    /// Called before the entry is removed.
    fn handle(&self, key: &K, value: &V, expiration: &E, now: &E, on_get: bool);
}

/// `NoopEvictionHandler`: does nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoopEvictionHandler;

impl<K, V, E> EvictionHandler<K, V, E> for NoopEvictionHandler {
    fn handle(&self, _key: &K, _value: &V, _expiration: &E, _now: &E, _on_get: bool) {}
}

/// `ExpiringCache::Evict`: tells the handler about an entry that is removed.
/// The caller removes the entry.
fn evict<K, V, E, H: EvictionHandler<K, V, E>>(
    handler: &H,
    key: &K,
    value: &V,
    expiration: &E,
    now: &E,
    on_get: bool,
) {
    handler.handle(key, value, expiration, now, on_get);
}

/// `ExpiringCache`. `C` compares expirations, and `H` is told about each
/// removed entry.
#[derive(Clone, Debug)]
pub struct ExpiringCache<K, V, E, C = StdLess, H = NoopEvictionHandler> {
    max_entries: usize,
    entries: BTreeMap<K, (V, E)>,
    expiration_comp: C,
    eviction_handler: H,
}

impl<K, V, E, C, H> ExpiringCache<K, V, E, C, H>
where
    K: Ord,
    C: ExpirationCompare<E>,
    H: EvictionHandler<K, V, E>,
{
    /// Creates an empty cache with the given comparison and handler.
    pub fn with_parts(max_entries: usize, expiration_comp: C, eviction_handler: H) -> Self {
        Self {
            max_entries,
            entries: BTreeMap::new(),
            expiration_comp,
            eviction_handler,
        }
    }

    /// Returns the value for `key` if it is present and not expired at `now`.
    /// An expired entry is removed (and reported to the handler with
    /// `on_get` true).
    pub fn get(&mut self, key: &K, now: &E) -> Option<&V> {
        let expired = match self.entries.get(key) {
            None => return None,
            Some((_, expiration)) => !self.expiration_comp.less(now, expiration),
        };
        if expired {
            if let Some((removed_key, (value, expiration))) = self.entries.remove_entry(key) {
                evict(
                    &self.eviction_handler,
                    &removed_key,
                    &value,
                    &expiration,
                    now,
                    true,
                );
            }
            return None;
        }
        self.entries.get(key).map(|(value, _)| value)
    }

    /// Sets the value and expiration of `key`. If `key` is new and the cache is
    /// full, expired entries are removed first. If that is not enough, the
    /// first entries in key order are removed until there is room.
    ///
    /// An existing key only gets its value and expiration replaced.
    pub fn put(&mut self, key: K, value: V, now: &E, expiration: E) {
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.0 = value;
            entry.1 = expiration;
            return;
        }
        if self.entries.len() == self.max_entries {
            self.compact(now);
        }
        self.entries.insert(key, (value, expiration));
    }

    /// Removes all entries without calling the handler.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// The number of entries.
    pub fn size(&self) -> usize {
        self.entries.len()
    }

    /// The maximum number of entries.
    pub fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// True when there are no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `Compact`. First removes every expired entry. If the cache is still
    /// full, removes entries from the start until there is room.
    fn compact(&mut self, now: &E) {
        let Self {
            max_entries,
            entries,
            expiration_comp,
            eviction_handler,
        } = self;
        entries.retain(|key, (value, expiration)| {
            if expiration_comp.less(now, expiration) {
                true
            } else {
                evict(eviction_handler, key, value, expiration, now, false);
                false
            }
        });

        if entries.len() < *max_entries {
            return;
        }
        while entries.len() >= *max_entries {
            let Some((key, (value, expiration))) = entries.pop_first() else {
                break;
            };
            evict(eviction_handler, &key, &value, &expiration, now, false);
        }
    }
}

impl<K, V, E, C, H> ExpiringCache<K, V, E, C, H>
where
    K: Ord,
    C: ExpirationCompare<E> + Default,
    H: EvictionHandler<K, V, E> + Default,
{
    /// Creates an empty cache with the default comparison and handler.
    pub fn new(max_entries: usize) -> Self {
        Self::with_parts(max_entries, C::default(), H::default())
    }
}

/// `ExpiringCache::Iterator`: visits the entries in key order. Use
/// [`ExpiringCacheIterator::new`] to start at the first entry.
///
/// In C++, `key()`, `value()` and `expiration()` are undefined at the end. Here
/// they return `None` instead.
pub struct ExpiringCacheIterator<'a, K, V, E> {
    rest: btree_map::Iter<'a, K, (V, E)>,
    current: Option<(&'a K, &'a (V, E))>,
}

impl<'a, K: Ord, V, E> ExpiringCacheIterator<'a, K, V, E> {
    /// Starts at the first entry of `entries`, which is the map of a cache.
    pub fn new<C, H>(cache: &'a ExpiringCache<K, V, E, C, H>) -> Self {
        let mut rest = cache.entries.iter();
        let current = rest.next();
        Self { rest, current }
    }

    /// True while there is a current entry.
    pub fn has_next(&self) -> bool {
        self.current.is_some()
    }

    /// Moves to the next entry. Does nothing at the end.
    pub fn advance(&mut self) {
        self.current = self.rest.next();
    }

    /// The key of the current entry.
    pub fn key(&self) -> Option<&'a K> {
        self.current.map(|(key, _)| key)
    }

    /// The value of the current entry.
    pub fn value(&self) -> Option<&'a V> {
        self.current.map(|(_, (value, _))| value)
    }

    /// The expiration of the current entry.
    pub fn expiration(&self) -> Option<&'a E> {
        self.current.map(|(_, (_, expiration))| expiration)
    }
}
