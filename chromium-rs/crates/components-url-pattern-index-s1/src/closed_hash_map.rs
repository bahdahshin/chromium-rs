// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/url_pattern_index/closed_hash_map.h.
//
// An insert-only map implemented as a hash table with open addressing. The
// table holds indices into `entries`; the index `u32::MAX` marks an empty slot.

use std::hash::Hash;

/// The value that marks a free slot in the hash table.
const EMPTY_SLOT: u32 = u32::MAX;

/// Returns a 64-bit hash of a key. Stands for the C++ hasher functors such as
/// `std::hash<KeyType>`.
pub trait KeyHasher<K> {
    fn hash_key(&self, key: &K) -> u64;
}

/// The hasher used by `HashMap`, which is `std::hash` in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StdKeyHasher;

impl<K: Hash> KeyHasher<K> for StdKeyHasher {
    fn hash_key(&self, key: &K) -> u64 {
        use std::hash::Hasher;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish()
    }
}

/// A strategy that finds a slot for a key by walking a probe sequence.
pub trait Prober<K> {
    /// Returns the index of a slot in `[0, table_size)` such that
    /// `compare(key, slot)` is true. `compare` must be true for at least one
    /// slot.
    fn find_slot<C: Fn(&K, u32) -> bool>(&self, key: &K, table_size: u32, compare: C) -> u32;
}

/// The default `Prober`: simple quadratic probing, where the probe sequence is
/// `hash(key)`, `hash(key) + 1`, `hash(key) + 3`, and so on, modulo the table
/// size. The table size must be a power of two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SimpleQuadraticProber<K, H = StdKeyHasher> {
    hasher: H,
    _key: std::marker::PhantomData<fn(&K)>,
}

impl<K, H> SimpleQuadraticProber<K, H> {
    /// Creates a prober that uses `hasher` to hash the keys.
    pub fn new(hasher: H) -> Self {
        Self {
            hasher,
            _key: std::marker::PhantomData,
        }
    }
}

impl<K, H: KeyHasher<K>> Prober<K> for SimpleQuadraticProber<K, H> {
    fn find_slot<C: Fn(&K, u32) -> bool>(&self, key: &K, table_size: u32, compare: C) -> u32 {
        debug_assert!(table_size > 0);
        debug_assert!(table_size & table_size.wrapping_sub(1) == 0);
        let mask = table_size.wrapping_sub(1);
        let mut slot_index = (self.hasher.hash_key(key) & u64::from(mask)) as u32;
        // The loop is finite: `compare` is true for at least one slot, and the
        // probe sequence visits every slot of a power-of-two table.
        let mut step_size: u32 = 1;
        while !compare(key, slot_index) {
            debug_assert!(step_size < table_size);
            slot_index = slot_index.wrapping_add(step_size) & mask;
            step_size = step_size.wrapping_add(1);
        }
        slot_index
    }
}

/// The default hash map: a `ClosedHashMap` with `SimpleQuadraticProber`.
pub type HashMap<K, V, H = StdKeyHasher> = ClosedHashMap<K, V, SimpleQuadraticProber<K, H>>;

/// An insert-only hash map with open addressing. It holds up to 2^30 keys
/// and keeps its table size in 32 bits on every platform.
///
/// The load factor is in (1/4, 1/2] after normal operation. The table exposes
/// its structure through `hash_table()` and `entries()`.
#[derive(Clone, Debug)]
pub struct ClosedHashMap<K, V, P> {
    hash_table: Vec<u32>,
    entries: Vec<(K, V)>,
    prober: P,
}

impl<K, V, P: Prober<K> + Default> Default for ClosedHashMap<K, V, P> {
    /// Creates an empty map with space for 4 distinct keys.
    fn default() -> Self {
        Self::with_capacity(4)
    }
}

impl<K, V, P: Prober<K> + Default> ClosedHashMap<K, V, P> {
    /// Creates an empty map with room for `capacity` distinct keys, so that
    /// no rehashing is needed before that many inserts.
    ///
    /// # Panics
    ///
    /// Panics if the required table size does not fit in 32 bits.
    pub fn with_capacity(capacity: u32) -> Self {
        Self::with_prober(capacity, P::default())
    }
}

impl<K, V, P: Prober<K>> ClosedHashMap<K, V, P> {
    /// Creates an empty map with room for `capacity` distinct keys that uses
    /// `prober` to find slots.
    ///
    /// # Panics
    ///
    /// Panics if the required table size does not fit in 32 bits.
    pub fn with_prober(capacity: u32, prober: P) -> Self {
        Self {
            hash_table: vec![EMPTY_SLOT; calculate_hash_table_size_for(capacity)],
            entries: Vec::with_capacity(capacity as usize),
            prober,
        }
    }

    /// Returns the number of distinct keys.
    pub fn size(&self) -> u32 {
        u32::try_from(self.entries.len()).unwrap_or(EMPTY_SLOT)
    }

    /// Returns the number of slots in the hash table.
    pub fn table_size(&self) -> u32 {
        u32::try_from(self.hash_table.len()).unwrap_or(EMPTY_SLOT)
    }

    /// Returns the hash table. Each element is an index into `entries()`, or
    /// `u32::MAX` for a free slot.
    pub fn hash_table(&self) -> &[u32] {
        &self.hash_table
    }

    /// Returns all inserted key-value pairs.
    pub fn entries(&self) -> &[(K, V)] {
        &self.entries
    }

    /// Returns the value stored for `key`, or `None` if `key` is not present.
    pub fn get(&self, key: &K) -> Option<&V>
    where
        K: PartialEq,
    {
        let slot = self.find_slot_for_key(key);
        let entry_index = self
            .hash_table
            .get(slot as usize)
            .copied()
            .unwrap_or(EMPTY_SLOT);
        if entry_index == EMPTY_SLOT {
            return None;
        }
        self.entries.get(entry_index as usize).map(|entry| &entry.1)
    }

    /// Associates `value` with `key` if `key` is not yet present, and returns
    /// true. Otherwise does nothing and returns false.
    pub fn insert(&mut self, key: K, value: V) -> bool
    where
        K: PartialEq,
    {
        let slot = self.find_slot_for_key(&key);
        if self
            .hash_table
            .get(slot as usize)
            .copied()
            .unwrap_or(EMPTY_SLOT)
            != EMPTY_SLOT
        {
            return false;
        }
        self.emplace_key_value(slot, key, value);
        true
    }

    /// Returns a mutable reference to the value stored for `key`. If `key` is
    /// not present, it is inserted with a default value first.
    pub fn get_or_insert_default(&mut self, key: &K) -> &mut V
    where
        K: PartialEq + Clone,
        V: Default,
    {
        let slot = self.find_slot_for_key(key);
        let mut entry_index = self
            .hash_table
            .get(slot as usize)
            .copied()
            .unwrap_or(EMPTY_SLOT);
        if entry_index == EMPTY_SLOT {
            entry_index = self.emplace_key_value(slot, key.clone(), V::default());
        }
        // `entry_index` is always a valid index into `entries`.
        &mut self.entries[entry_index as usize].1
    }

    /// Resizes the hash table, if needed, so that at least `capacity` distinct
    /// keys fit with a load factor of at most 1/2.
    ///
    /// # Panics
    ///
    /// Panics if the required table size does not fit in 32 bits.
    pub fn rehash(&mut self, capacity: u32)
    where
        K: PartialEq,
    {
        if (capacity as usize) <= self.hash_table.len() / 2 {
            return;
        }
        debug_assert!(self.entries.len() as u64 <= u64::from(EMPTY_SLOT));
        self.hash_table = vec![EMPTY_SLOT; calculate_hash_table_size_for(capacity)];
        for index in 0..self.entries.len() {
            let slot = self.find_slot_for_key(&self.entries[index].0);
            debug_assert!(self.hash_table.get(slot as usize) == Some(&EMPTY_SLOT));
            if let Some(entry) = self.hash_table.get_mut(slot as usize) {
                *entry = index as u32;
            }
        }
    }

    /// Reserves space so that `capacity` distinct keys fit with a load factor
    /// of at most 1/2.
    ///
    /// # Panics
    ///
    /// Panics if the required table size does not fit in 32 bits.
    pub fn reserve(&mut self, capacity: u32)
    where
        K: PartialEq,
    {
        self.rehash(capacity);
        let additional = (capacity as usize).saturating_sub(self.entries.len());
        self.entries.reserve(additional);
    }

    /// Adds a new key-value pair and returns the index of the new entry. The
    /// table is rehashed if the new entry pushes the load factor above 1/2;
    /// otherwise the entry goes into `slot`.
    ///
    /// # Panics
    ///
    /// Panics if the entry index does not fit below `u32::MAX`.
    fn emplace_key_value(&mut self, slot: u32, key: K, value: V) -> u32
    where
        K: PartialEq,
    {
        let entry_index = self.entries.len();
        assert!(
            entry_index < EMPTY_SLOT as usize,
            "too many entries in the hash map"
        );
        let entry_index = entry_index as u32;
        self.entries.push((key, value));
        if (entry_index as usize) >= self.hash_table.len() / 2 {
            self.rehash(entry_index + 1);
        } else {
            debug_assert!((slot as usize) < self.hash_table.len());
            if let Some(entry) = self.hash_table.get_mut(slot as usize) {
                debug_assert!(*entry == EMPTY_SLOT);
                *entry = entry_index;
            }
        }
        entry_index
    }

    /// Finds a slot that is either empty, so that the key is not stored, or
    /// holds the key.
    fn find_slot_for_key(&self, key: &K) -> u32
    where
        K: PartialEq,
    {
        let table_size = self.table_size();
        self.prober.find_slot(key, table_size, |key, slot_index| {
            let entry_index = self
                .hash_table
                .get(slot_index as usize)
                .copied()
                .unwrap_or(EMPTY_SLOT);
            entry_index == EMPTY_SLOT
                || self
                    .entries
                    .get(entry_index as usize)
                    .is_some_and(|entry| entry.0 == *key)
        })
    }
}

/// Returns the number of hash table slots that keeps the load factor between
/// 1/4 and 1/2 for `capacity` keys. The result is a power of two.
///
/// # Panics
///
/// Panics if the result does not fit in 32 bits.
fn calculate_hash_table_size_for(capacity: u32) -> usize {
    let size = (u64::from(capacity) * 2).next_power_of_two();
    assert!(
        size <= u64::from(u32::MAX),
        "hash table size does not fit in 32 bits"
    );
    size as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestMap<K, V> = HashMap<K, V>;

    fn expect_hash_map_integrity<K, V, P: Prober<K>>(
        map: &ClosedHashMap<K, V, P>,
        min_capacity: u32,
    ) {
        assert_eq!(map.entries().len() as u32, map.size());
        assert_eq!(map.hash_table().len() as u32, map.table_size());
        assert!(map.size() * 2 <= map.table_size());
        assert!(min_capacity * 2 <= map.table_size());
        let mut entry_is_referenced = vec![false; map.size() as usize];
        for (i, &entry_index) in map.hash_table().iter().enumerate() {
            if entry_index >= map.size() {
                continue;
            }
            assert!(!entry_is_referenced[entry_index as usize], "slot {i}");
            entry_is_referenced[entry_index as usize] = true;
        }
        for (i, referenced) in entry_is_referenced.iter().enumerate() {
            assert!(*referenced, "entry index {i}");
        }
    }

    fn expect_empty_map<K, V, P: Prober<K>>(map: &ClosedHashMap<K, V, P>, min_capacity: u32) {
        expect_hash_map_integrity(map, min_capacity);
        assert_eq!(0, map.size());
    }

    #[test]
    fn empty_map_default() {
        let hm: TestMap<i32, i32> = HashMap::default();
        expect_empty_map(&hm, 0);
        assert_eq!(hm.get(&0), None);
        assert_eq!(hm.get(&100500), None);
        assert!(hm.table_size() > 0);
    }

    #[test]
    fn empty_map_with_capacity() {
        let hm: TestMap<i32, i32> = HashMap::with_capacity(100);
        expect_empty_map(&hm, 100);
        assert_eq!(hm.get(&0), None);
        assert_eq!(hm.get(&100500), None);
    }

    #[test]
    fn insert_distinct_and_get() {
        let mut hm: TestMap<i32, i32> = HashMap::default();
        let keys = [1, 5, 10, 3, -100500];
        for key in keys {
            assert!(hm.insert(key, -key));
            expect_hash_map_integrity(&hm, 0);
        }
        for key in keys {
            assert_eq!(hm.get(&key), Some(&-key));
        }
        assert_eq!(hm.get(&1234567), None);
    }

    #[test]
    fn insert_existing_and_get() {
        let mut hm: TestMap<i32, i32> = HashMap::default();
        assert!(hm.insert(123, -123));
        assert!(!hm.insert(123, -124));
        expect_hash_map_integrity(&hm, 0);
        assert_eq!(hm.get(&123), Some(&-123));
    }

    #[test]
    fn insert_many_keys_with_custom_hasher() {
        use crate::uint64_hasher::Uint64ToUint32Hasher;
        type CustomProber = SimpleQuadraticProber<u64, Uint64ToUint32Hasher>;
        let mut hm: ClosedHashMap<u64, String, CustomProber> = ClosedHashMap::default();
        expect_empty_map(&hm, 0);

        let mut entries: Vec<(u64, String)> = Vec::new();
        let mut key: u64 = 10;
        let mut i: u64 = 0;
        while key < 1_000_000 {
            i += 1;
            entries.push((key, key.to_string()));
            key += i;
        }

        let mut expected_size = 0u32;
        for (key, value) in &entries {
            assert!(hm.insert(*key, value.clone()));
            assert!(!hm.insert(*key, "-1".to_string()));
            expected_size += 1;
            assert_eq!(expected_size, hm.size());
            assert!(expected_size * 2 <= hm.table_size());
        }
        expect_hash_map_integrity(&hm, 0);
        for (key, value) in &entries {
            assert_eq!(hm.get(key), Some(value));
        }
    }

    #[test]
    fn operator_brackets() {
        let mut hm: TestMap<i32, i32> = HashMap::default();
        for i in 0..5 {
            let expected_size = if i > 0 { 1 } else { 0 };
            assert_eq!(expected_size, hm.size());
            let mut expected_value = (i + 1) * 10;
            *hm.get_or_insert_default(&123) = expected_value;
            assert_eq!(1, hm.size());
            assert_eq!(hm.get(&123), Some(&expected_value));
            assert_eq!(*hm.get_or_insert_default(&123), expected_value);
            assert_eq!(1, hm.size());
            expected_value *= 100;
            *hm.get_or_insert_default(&123) = expected_value;
            assert_eq!(*hm.get_or_insert_default(&123), expected_value);
        }
    }

    #[test]
    fn manual_rehash() {
        let mut hm: TestMap<i32, i32> = HashMap::with_capacity(3);
        let expected_table_size = hm.table_size();
        let keys = [1, 5, 10];
        for key in keys {
            assert!(hm.insert(key, -key));
        }
        // No rehashing occurred.
        assert_eq!(expected_table_size, hm.table_size());
        for i in 1..=2u32 {
            for key in keys {
                assert_eq!(hm.get(&key), Some(&-key));
            }
            hm.rehash(100 * i);
            expect_hash_map_integrity(&hm, 100 * i);
        }
    }

    #[test]
    fn table_size_for_capacity() {
        let mut zero_map: TestMap<i32, i32> = HashMap::with_capacity(0);
        assert_eq!(1, zero_map.table_size());
        assert_eq!(zero_map.get(&42), None);
        assert!(zero_map.insert(42, 7));
        assert_eq!(2, zero_map.table_size());
        expect_hash_map_integrity(&zero_map, 1);
        assert_eq!(2, TestMap::<i32, i32>::with_capacity(1).table_size());
        assert_eq!(4, TestMap::<i32, i32>::with_capacity(2).table_size());
        assert_eq!(8, TestMap::<i32, i32>::with_capacity(3).table_size());
        assert_eq!(8, TestMap::<i32, i32>::with_capacity(4).table_size());
        assert_eq!(16, TestMap::<i32, i32>::with_capacity(5).table_size());
    }
}
