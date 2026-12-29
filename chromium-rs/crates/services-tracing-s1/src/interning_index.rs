// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::InterningIndex`: maps values to small interned IDs, with one
//! fixed-size cache per value type.
//!
//! The C++ template takes a list of value types and a list of cache sizes. Here
//! the caller writes a struct with one [`IndexCache`] field per value type,
//! implements [`CacheSet`] for it (the struct plays the role of the C++
//! `std::tuple`), and implements [`CacheFor`] once for each value type. The IDs
//! are shared by all caches, as in C++.
//!
//! Positions are below the cache size, which is checked when the cache is
//! made, so the indexing in this module cannot go out of range.

/// `tracing::InterningID`. ID 0 means that a field is not set.
pub type InterningID = u32;

/// `tracing::InterningIndexEntry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct InterningIndexEntry {
    pub id: InterningID,
    /// Whether the entry was emitted since the last reset of the emitted state.
    /// If false, the sink should (re)emit the entry in the current packet.
    pub was_emitted: bool,
}

/// `tracing::InterningIndex<...>::IndexCache<ValueType, N>`: a ring of `N` keys
/// and entries. `N` must be a power of two.
#[derive(Debug)]
pub struct IndexCache<V, const N: usize> {
    /// Number of entries that have been assigned an ID, at most `N`.
    valid_index: usize,
    current_index: usize,
    keys: [V; N],
    values: [InterningIndexEntry; N],
}

impl<V: Default, const N: usize> Default for IndexCache<V, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V: Default, const N: usize> IndexCache<V, N> {
    /// `IndexCache::IndexCache`.
    pub fn new() -> Self {
        // The C++ code has a static_assert. A ring position is taken with "% N",
        // which needs a power of two.
        const { assert!(N != 0 && (N & (N - 1)) == 0) };
        Self {
            valid_index: 0,
            current_index: 0,
            keys: std::array::from_fn(|_| V::default()),
            values: [InterningIndexEntry::default(); N],
        }
    }

    /// `IndexCache::Clear`. Only the keys are reset, as in C++. The entries
    /// are not used until they are inserted again.
    pub fn clear(&mut self) {
        for key in self.keys.iter_mut() {
            *key = V::default();
        }
        self.valid_index = 0;
        self.current_index = 0;
    }

    /// `IndexCache::ResetStateForValueType`, for one cache. With `clear`, the
    /// cache is cleared. Otherwise all valid entries are marked as not emitted.
    pub fn reset_state(&mut self, clear: bool) {
        if clear {
            self.clear();
        } else {
            for entry in self.values.iter_mut().take(self.valid_index) {
                entry.was_emitted = false;
            }
        }
    }
}

impl<V: PartialEq, const N: usize> IndexCache<V, N> {
    /// `IndexCache::Find`: the position of `value` among the valid keys, or
    /// [`IndexCache::end`] if it is not there. Keys after `valid_index` are never
    /// searched.
    pub fn find(&self, value: &V) -> usize {
        self.keys
            .iter()
            .take(self.valid_index)
            .position(|key| key == value)
            .unwrap_or(self.valid_index)
    }

    /// `IndexCache::Insert`: stores the key and entry at the next ring position,
    /// which evicts the oldest entry once the cache is full. Returns that
    /// position.
    pub fn insert(&mut self, key: V, value: InterningIndexEntry) -> usize {
        let position = self.current_index % N;
        self.current_index = self.current_index.wrapping_add(1);
        self.keys[position] = key;
        self.values[position] = value;
        self.valid_index = (self.valid_index + 1).min(N);
        position
    }
}

impl<V, const N: usize> IndexCache<V, N> {
    /// `IndexCache::begin`: the first valid position.
    pub fn begin(&self) -> usize {
        0
    }

    /// `IndexCache::end`: the position after the last valid entry.
    pub fn end(&self) -> usize {
        self.valid_index
    }

    /// The entry at a position returned by [`IndexCache::find`] or
    /// [`IndexCache::insert`].
    pub fn entry_mut(&mut self, position: usize) -> &mut InterningIndexEntry {
        &mut self.values[position]
    }

    /// The valid entries, in ring order.
    pub fn entries_mut(&mut self) -> impl Iterator<Item = &mut InterningIndexEntry> {
        let end = self.end();
        self.values.iter_mut().take(end)
    }
}

/// The caches of one index, the C++ `std::tuple` of `IndexCache`s. The caller
/// implements it for its struct.
pub trait CacheSet {
    /// `InterningIndex::ResetStateHelper`: resets every cache, as
    /// [`IndexCache::reset_state`] does.
    fn reset_state(&mut self, clear: bool);
}

/// The cache of the value type `V`, the C++ `GetCache<ValueType>()`.
pub trait CacheFor<V, const N: usize> {
    fn cache(&mut self) -> &mut IndexCache<V, N>;
}

/// `tracing::InterningIndex<TypeList<...>, SizeList<...>>`.
#[derive(Debug)]
pub struct InterningIndex<C> {
    caches: C,
    next_id: InterningID,
}

impl<C: Default> InterningIndex<C> {
    /// `InterningIndex::InterningIndex`.
    pub fn new() -> Self {
        Self {
            caches: C::default(),
            next_id: 1,
        }
    }
}

impl<C: Default> Default for InterningIndex<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C> InterningIndex<C> {
    /// `InterningIndex::GetCache`: the cache for `V`.
    pub fn get_cache<V, const N: usize>(&mut self) -> &mut IndexCache<V, N>
    where
        C: CacheFor<V, N>,
    {
        self.caches.cache()
    }

    /// `InterningIndex::LookupOrAdd`. Returns the entry for `value`, adding it if
    /// it is not in the index or was evicted. If the returned `was_emitted` is
    /// false, the caller should emit the entry in the current packet.
    pub fn lookup_or_add<V, const N: usize>(&mut self, value: &V) -> InterningIndexEntry
    where
        V: Clone + PartialEq,
        C: CacheFor<V, N>,
    {
        let mut position = self.caches.cache().find(value);
        if position == self.caches.cache().end() {
            let id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1);
            position = self.caches.cache().insert(
                value.clone(),
                InterningIndexEntry {
                    id,
                    was_emitted: false,
                },
            );
        }
        let entry = self.caches.cache().entry_mut(position);
        debug_assert!(entry.id != 0);
        let was_emitted = entry.was_emitted;
        // The caller will (re)emit the entry, so mark it as emitted.
        entry.was_emitted = true;
        InterningIndexEntry {
            id: entry.id,
            was_emitted,
        }
    }
}

impl<C: CacheSet> InterningIndex<C> {
    /// `InterningIndex::ResetEmittedState`: all entries are emitted again when
    /// they are next accessed.
    pub fn reset_emitted_state(&mut self) {
        self.caches.reset_state(false);
    }

    /// `InterningIndex::Clear`: removes all entries and restarts the IDs at 1.
    pub fn clear(&mut self) {
        self.caches.reset_state(true);
        self.next_id = 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default)]
    struct Caches {
        names: IndexCache<String, 2>,
        numbers: IndexCache<u64, 4>,
    }

    impl CacheSet for Caches {
        fn reset_state(&mut self, clear: bool) {
            self.names.reset_state(clear);
            self.numbers.reset_state(clear);
        }
    }

    impl CacheFor<String, 2> for Caches {
        fn cache(&mut self) -> &mut IndexCache<String, 2> {
            &mut self.names
        }
    }

    impl CacheFor<u64, 4> for Caches {
        fn cache(&mut self) -> &mut IndexCache<u64, 4> {
            &mut self.numbers
        }
    }

    fn lookup(index: &mut InterningIndex<Caches>, name: &str) -> InterningIndexEntry {
        index.lookup_or_add::<String, 2>(&name.to_string())
    }

    #[test]
    fn first_lookup_adds_and_second_lookup_is_emitted() {
        let mut index: InterningIndex<Caches> = InterningIndex::new();
        assert_eq!(
            lookup(&mut index, "a"),
            InterningIndexEntry {
                id: 1,
                was_emitted: false
            }
        );
        assert_eq!(
            lookup(&mut index, "a"),
            InterningIndexEntry {
                id: 1,
                was_emitted: true
            }
        );
        // The IDs are shared by all the caches.
        let number = index.lookup_or_add::<u64, 4>(&7);
        assert_eq!(
            number,
            InterningIndexEntry {
                id: 2,
                was_emitted: false
            }
        );
    }

    #[test]
    fn full_cache_replaces_the_oldest_entry() {
        let mut index: InterningIndex<Caches> = InterningIndex::new();
        assert_eq!(lookup(&mut index, "a").id, 1);
        assert_eq!(lookup(&mut index, "b").id, 2);
        // The cache holds two entries, so "a" is replaced.
        assert_eq!(lookup(&mut index, "c").id, 3);
        // "a" is not found and gets a new ID. It replaces "b".
        assert_eq!(
            lookup(&mut index, "a"),
            InterningIndexEntry {
                id: 4,
                was_emitted: false
            }
        );
        assert_eq!(
            lookup(&mut index, "b"),
            InterningIndexEntry {
                id: 5,
                was_emitted: false
            }
        );
    }

    #[test]
    fn reset_emitted_state_keeps_the_ids() {
        let mut index: InterningIndex<Caches> = InterningIndex::new();
        assert_eq!(lookup(&mut index, "a").id, 1);
        index.reset_emitted_state();
        assert_eq!(
            lookup(&mut index, "a"),
            InterningIndexEntry {
                id: 1,
                was_emitted: false
            }
        );
        assert_eq!(
            lookup(&mut index, "a"),
            InterningIndexEntry {
                id: 1,
                was_emitted: true
            }
        );
    }

    #[test]
    fn clear_restarts_the_ids() {
        let mut index: InterningIndex<Caches> = InterningIndex::new();
        assert_eq!(lookup(&mut index, "a").id, 1);
        assert_eq!(lookup(&mut index, "b").id, 2);
        index.clear();
        assert_eq!(
            lookup(&mut index, "a"),
            InterningIndexEntry {
                id: 1,
                was_emitted: false
            }
        );
        assert_eq!(index.get_cache::<String, 2>().end(), 1);
    }
}
