// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/indexed_pair_set.h`: a set of `(Key, Entry)`
//! pairs, where each entry has a sub-key, that is cheap when a key has only one
//! entry.
//!
//! The C++ template takes the sub-key from the entry with `Traits`. Here the
//! `Traits` parameter is a type that implements [`IndexedPairTraits`]. The
//! default, [`EntryIsSubKey`], is the C++ specialization for an entry that is
//! its own sub-key.
//!
//! The C++ `absl::flat_hash_map` is a `std::collections::HashMap` here, so the
//! iteration order of [`IndexedPairSet::for_each`] is not the one of C++.

use std::collections::HashMap;
use std::hash::Hash;
use std::marker::PhantomData;

/// `IndexedPairTraits<SubKey, Entry>`: how the sub-key of an entry is read.
pub trait IndexedPairTraits<SubKey, Entry> {
    /// `GetSubKey(entry)`: the sub-key of `entry`.
    fn get_sub_key(entry: &Entry) -> &SubKey;
}

/// `IndexedPairTraits<SubKey, SubKey>`: the entry is the sub-key itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EntryIsSubKey;

impl<SubKey> IndexedPairTraits<SubKey, SubKey> for EntryIsSubKey {
    /// `IndexedPairTraits<SubKey, SubKey>::GetSubKey`.
    fn get_sub_key(entry: &SubKey) -> &SubKey {
        entry
    }
}

/// Where a `(key, sub_key)` pair is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Location {
    /// The entry is the representative of its key, in `primary_map`.
    Primary,
    /// The entry is at this index of the key's list in `secondary_map`.
    Secondary(usize),
}

/// `IndexedPairSet<Key, SubKey, Entry, Traits>`.
///
/// The first entry of each key is kept in `primary_map`. The other entries of
/// the same key are kept in `secondary_map`, which has a list only for the keys
/// that have more than one entry.
///
/// The C++ `Find` copies the entries, so the Rust `find` needs `Entry: Clone`.
/// The C++ `Contains(key)` and `Contains(key, sub_key)` overloads are
/// [`IndexedPairSet::contains`] and [`IndexedPairSet::contains_pair`].
/// The C++ move operations are the Rust moves. [`Default`] and
/// [`std::mem::take`] give the empty set that a moved-from C++ object is.
#[derive(Debug)]
pub struct IndexedPairSet<Key, SubKey, Entry, Traits = EntryIsSubKey>
where
    Key: Eq + Hash,
{
    primary_map: HashMap<Key, Entry>,
    secondary_map: HashMap<Key, Vec<Entry>>,
    size: usize,
    _traits: PhantomData<fn() -> (SubKey, Traits)>,
}

impl<Key, SubKey, Entry, Traits> Default for IndexedPairSet<Key, SubKey, Entry, Traits>
where
    Key: Eq + Hash,
{
    /// `IndexedPairSet() = default`.
    fn default() -> Self {
        Self {
            primary_map: HashMap::new(),
            secondary_map: HashMap::new(),
            size: 0,
            _traits: PhantomData,
        }
    }
}

impl<Key, SubKey, Entry, Traits> IndexedPairSet<Key, SubKey, Entry, Traits>
where
    Key: Eq + Hash,
    SubKey: Eq,
    Traits: IndexedPairTraits<SubKey, Entry>,
{
    /// `IndexedPairSet()`: an empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Insert(key, entry)`: inserts an entry if the `(key, sub_key)` pair is
    /// not already there. Returns true if it was inserted, false if it existed.
    pub fn insert(&mut self, key: Key, entry: Entry) -> bool {
        let sub_key = Traits::get_sub_key(&entry);
        match self.primary_map.get(&key) {
            None => {
                // The key is new, so the entry goes into `primary_map`.
                self.primary_map.insert(key, entry);
                self.size += 1;
                return true;
            }
            Some(primary_entry) => {
                if Traits::get_sub_key(primary_entry) == sub_key {
                    // The exact pair is already in `primary_map`.
                    return false;
                }
            }
        }
        let secondary_entries = self.secondary_map.entry(key).or_default();
        if secondary_entries
            .iter()
            .any(|e| Traits::get_sub_key(e) == sub_key)
        {
            // The exact pair is already in `secondary_map`.
            return false;
        }
        secondary_entries.push(entry);
        self.size += 1;
        true
    }

    /// `Find(key)`: all entries of `key`, the primary one first.
    pub fn find(&self, key: &Key) -> Vec<Entry>
    where
        Entry: Clone,
    {
        let mut results = Vec::new();
        let Some(primary_entry) = self.primary_map.get(key) else {
            return results;
        };
        results.push(primary_entry.clone());
        if let Some(secondary_entries) = self.secondary_map.get(key) {
            results.extend(secondary_entries.iter().cloned());
        }
        results
    }

    /// `Remove(key, sub_key)`: removes the entry of the pair. Returns true if
    /// it was found and removed.
    pub fn remove(&mut self, key: &Key, sub_key: &SubKey) -> bool {
        let Some(primary_entry) = self.primary_map.get_mut(key) else {
            // The key does not exist.
            return false;
        };
        if Traits::get_sub_key(primary_entry) == sub_key {
            // The entry to remove is the representative in `primary_map`.
            if let Some(secondary_entries) = self.secondary_map.get_mut(key) {
                // Promote an entry from `secondary_map`.
                assert!(
                    !secondary_entries.is_empty(),
                    "IndexedPairSet: empty secondary list"
                );
                if let Some(promoted) = secondary_entries.pop() {
                    *primary_entry = promoted;
                }
                if secondary_entries.is_empty() {
                    self.secondary_map.remove(key);
                }
            } else {
                // There are no other entries, so only `primary_map` changes.
                self.primary_map.remove(key);
            }
            self.size -= 1;
            return true;
        }
        // The entry to remove is not the representative, so look in
        // `secondary_map`.
        if let Some(secondary_entries) = self.secondary_map.get_mut(key) {
            if let Some(index) = secondary_entries
                .iter()
                .position(|e| Traits::get_sub_key(e) == sub_key)
            {
                secondary_entries.remove(index);
                if secondary_entries.is_empty() {
                    self.secondary_map.remove(key);
                }
                self.size -= 1;
                return true;
            }
        }
        // The entry was not found.
        false
    }

    /// `Get(key, sub_key)`: the entry of the pair, if it exists.
    pub fn get(&self, key: &Key, sub_key: &SubKey) -> Option<&Entry> {
        match self.locate(key, sub_key)? {
            Location::Primary => self.primary_map.get(key),
            Location::Secondary(index) => self.secondary_map.get(key)?.get(index),
        }
    }

    /// `Get(key, sub_key)` for a mutable entry: the entry of the pair, if it
    /// exists.
    pub fn get_mut(&mut self, key: &Key, sub_key: &SubKey) -> Option<&mut Entry> {
        match self.locate(key, sub_key)? {
            Location::Primary => self.primary_map.get_mut(key),
            Location::Secondary(index) => self.secondary_map.get_mut(key)?.get_mut(index),
        }
    }

    /// Finds where the pair is stored.
    fn locate(&self, key: &Key, sub_key: &SubKey) -> Option<Location> {
        let primary_entry = self.primary_map.get(key)?;
        if Traits::get_sub_key(primary_entry) == sub_key {
            return Some(Location::Primary);
        }
        let secondary_entries = self.secondary_map.get(key)?;
        secondary_entries
            .iter()
            .position(|e| Traits::get_sub_key(e) == sub_key)
            .map(Location::Secondary)
    }

    /// `Contains(key)`: true if the key exists. This is a fast lookup.
    pub fn contains(&self, key: &Key) -> bool {
        self.primary_map.contains_key(key)
    }

    /// `Contains(key, sub_key)`: true if the pair exists.
    pub fn contains_pair(&self, key: &Key, sub_key: &SubKey) -> bool {
        self.get(key, sub_key).is_some()
    }

    /// `size()`: the number of entries.
    pub fn size(&self) -> usize {
        self.size
    }

    /// `empty()`: true if there are no entries.
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    /// `Clear()`: removes all entries.
    pub fn clear(&mut self) {
        self.primary_map.clear();
        self.secondary_map.clear();
        self.size = 0;
    }

    /// `HasMultipleEntries(key)`: true if `key` has more than one entry.
    pub fn has_multiple_entries(&self, key: &Key) -> bool {
        self.secondary_map.contains_key(key)
    }

    /// `TryGetSingleSubKey(key)`: the sub-key of `key`, if `key` has exactly one
    /// entry. Otherwise, including when `key` does not exist, it is `None`.
    pub fn try_get_single_sub_key(&self, key: &Key) -> Option<SubKey>
    where
        SubKey: Clone,
    {
        if self.has_multiple_entries(key) {
            return None;
        }
        self.primary_map
            .get(key)
            .map(|entry| Traits::get_sub_key(entry).clone())
    }

    /// `ForEach(callback)`: calls `callback` with the key and each entry, the
    /// primary entries first, then the secondary ones.
    pub fn for_each<F>(&self, mut callback: F)
    where
        F: FnMut(&Key, &Entry),
    {
        for (key, entry) in &self.primary_map {
            callback(key, entry);
        }
        for (key, secondary_entries) in &self.secondary_map {
            for entry in secondary_entries {
                callback(key, entry);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Set = IndexedPairSet<i64, i64, i64>;

    fn sorted(mut v: Vec<i64>) -> Vec<i64> {
        v.sort_unstable();
        v
    }

    #[test]
    fn empty_initially() {
        let set_ = Set::new();
        assert!(set_.is_empty());
        assert_eq!(0, set_.size());
    }

    #[test]
    fn insert_and_find_single_value() {
        let mut set_ = Set::new();
        assert!(set_.insert(10, 100));
        assert!(!set_.is_empty());
        assert_eq!(1, set_.size());
        assert!(set_.contains(&10));
        let entries = set_.find(&10);
        assert_eq!(1, entries.len());
        assert_eq!(100, entries[0]);
    }

    #[test]
    fn insert_duplicate_pair() {
        let mut set_ = Set::new();
        assert!(set_.insert(10, 100));
        assert_eq!(1, set_.size());
        // Inserting the exact same pair does nothing and returns false.
        assert!(!set_.insert(10, 100));
        assert_eq!(1, set_.size());
        assert!(set_.insert(10, 200));
        assert_eq!(2, set_.size());
        // Inserting the exact same pair which is in the secondary map does
        // nothing and returns false.
        assert!(!set_.insert(10, 200));
        assert_eq!(2, set_.size());
    }

    #[test]
    fn insert_duplicate_key() {
        let mut set_ = Set::new();
        assert!(set_.insert(10, 100));
        assert!(set_.insert(10, 200));
        assert_eq!(2, set_.size());
        assert_eq!(vec![100, 200], sorted(set_.find(&10)));
        assert!(set_.insert(10, 300));
        assert_eq!(3, set_.size());
        assert_eq!(vec![100, 200, 300], sorted(set_.find(&10)));
    }

    #[test]
    fn contains() {
        let mut set_ = Set::new();
        assert!(set_.insert(10, 100));
        assert!(set_.insert(20, 200));
        assert!(set_.insert(10, 300));
        assert!(set_.contains(&10));
        assert!(set_.contains(&20));
        // A key that does not exist.
        assert!(!set_.contains(&99));
    }

    #[test]
    fn contains_pair() {
        let mut set_ = Set::new();
        // A key that does not exist.
        assert!(!set_.contains_pair(&10, &100));
        set_.insert(10, 100);
        // A match in the primary map.
        assert!(set_.contains_pair(&10, &100));
        // The key exists, but the value does not match the primary entry.
        assert!(!set_.contains_pair(&10, &200));
        set_.insert(10, 200);
        assert!(set_.contains_pair(&10, &100));
        // A match in the secondary map.
        assert!(set_.contains_pair(&10, &200));
        // The key exists, but the value matches neither entry.
        assert!(!set_.contains_pair(&10, &300));
        set_.insert(20, 300);
        assert!(set_.contains_pair(&20, &300));
    }

    #[test]
    fn clear() {
        let mut set_ = Set::new();
        assert!(set_.insert(10, 100));
        assert!(set_.insert(20, 200));
        assert!(!set_.is_empty());
        set_.clear();
        assert!(set_.is_empty());
        assert_eq!(0, set_.size());
        assert!(!set_.contains(&10));
        assert!(set_.find(&20).is_empty());
    }

    #[test]
    fn remove_non_existent() {
        let mut set_ = Set::new();
        assert!(set_.insert(10, 100));
        // A non-existent key.
        assert!(!set_.remove(&99, &999));
        // A non-existent value.
        assert!(!set_.remove(&10, &999));
        assert_eq!(1, set_.size());
    }

    #[test]
    fn remove_single_value() {
        let mut set_ = Set::new();
        assert!(set_.insert(10, 100));
        assert!(set_.remove(&10, &100));
        assert_eq!(0, set_.size());
        assert!(set_.is_empty());
        assert!(!set_.contains(&10));
        assert!(set_.find(&10).is_empty());
    }

    #[test]
    fn remove_multiple_values_for_key() {
        let mut set_ = Set::new();
        assert!(set_.insert(10, 100));
        assert!(set_.insert(10, 200));
        assert!(set_.insert(10, 300));
        assert_eq!(3, set_.size());
        // Remove a value from the secondary map.
        assert!(set_.remove(&10, &200));
        assert_eq!(2, set_.size());
        assert!(set_.contains(&10));
        assert_eq!(vec![100, 300], sorted(set_.find(&10)));
        // Remove a value from the primary map, which promotes one.
        assert!(set_.remove(&10, &100));
        assert_eq!(1, set_.size());
        assert_eq!(vec![300], sorted(set_.find(&10)));
        // Remove the final value.
        assert!(set_.remove(&10, &300));
        assert_eq!(0, set_.size());
        assert!(!set_.contains(&10));
    }

    #[test]
    fn remove_promotes_from_additional_map() {
        let mut set_ = Set::new();
        set_.insert(10, 100);
        set_.insert(10, 200);
        set_.insert(10, 300);
        // This removes 100 from the primary map and promotes one of 200 or 300.
        assert!(set_.remove(&10, &100));
        assert_eq!(2, set_.size());
        assert_eq!(vec![200, 300], sorted(set_.find(&10)));
    }

    #[test]
    fn remove_last_from_additional_map_empties_set() {
        let mut set_ = Set::new();
        set_.insert(10, 100);
        set_.insert(10, 200);
        // Remove the value from the secondary map.
        assert!(set_.remove(&10, &200));
        assert_eq!(1, set_.size());
        assert_eq!(vec![100], sorted(set_.find(&10)));
        // Inserting a new value works as expected.
        assert!(set_.insert(10, 300));
        assert_eq!(2, set_.size());
        assert_eq!(vec![100, 300], sorted(set_.find(&10)));
    }

    #[test]
    fn remove_from_additional_map_then_insert_new_value() {
        let mut set_ = Set::new();
        assert!(set_.insert(10, 100));
        assert!(set_.insert(10, 200));
        assert!(set_.insert(20, 300));
        assert_eq!(3, set_.size());
        // Remove the only value for key 10 from the secondary map.
        assert!(set_.remove(&10, &200));
        assert_eq!(2, set_.size());
        // Inserting a new value for key 10 goes into the secondary map.
        assert!(set_.insert(10, 400));
        assert_eq!(3, set_.size());
        assert_eq!(vec![100, 400], sorted(set_.find(&10)));
    }

    #[test]
    fn move_constructor() {
        let mut set_ = Set::new();
        set_.insert(10, 100);
        set_.insert(20, 200);
        assert_eq!(2, set_.size());
        let new_set = std::mem::take(&mut set_);
        // The old set is empty.
        assert_eq!(0, set_.size());
        assert!(set_.is_empty());
        // The new set has the data.
        assert_eq!(2, new_set.size());
        assert!(new_set.contains(&10));
        assert!(new_set.contains(&20));
        assert_eq!(vec![100], sorted(new_set.find(&10)));
        assert_eq!(vec![200], sorted(new_set.find(&20)));
    }

    #[test]
    fn move_assignment() {
        let mut set_ = Set::new();
        set_.insert(10, 100);
        set_.insert(20, 200);
        let mut new_set = Set::new();
        new_set.insert(30, 300);
        new_set = std::mem::take(&mut set_);
        // The old set is empty.
        assert_eq!(0, set_.size());
        assert!(set_.is_empty());
        // The new set has the moved data.
        assert_eq!(2, new_set.size());
        assert!(new_set.contains(&10));
        assert!(new_set.contains(&20));
        assert_eq!(vec![100], sorted(new_set.find(&10)));
        assert_eq!(vec![200], sorted(new_set.find(&20)));
        // The original data is gone.
        assert!(!new_set.contains(&30));
    }

    #[test]
    fn move_assignment_self() {
        let mut set_ = Set::new();
        set_.insert(10, 100);
        set_.insert(20, 200);
        assert_eq!(2, set_.size());
        // `set_ = std::move(set_)`: the set is moved out and back in.
        set_ = std::convert::identity(set_);
        // The set is unchanged.
        assert_eq!(2, set_.size());
        assert!(set_.contains(&10));
        assert!(set_.contains(&20));
        assert_eq!(vec![100], sorted(set_.find(&10)));
        assert_eq!(vec![200], sorted(set_.find(&20)));
    }

    #[test]
    fn remove_last_value_from_secondary_map_removes_key() {
        let mut set_ = Set::new();
        set_.insert(10, 100);
        set_.insert(10, 200);
        assert!(set_.has_multiple_entries(&10));
        assert!(set_.remove(&10, &200));
        assert_eq!(1, set_.size());
        assert_eq!(vec![100], sorted(set_.find(&10)));
        // The key is no longer in the secondary map.
        assert!(!set_.has_multiple_entries(&10));
    }

    #[test]
    fn remove_and_promote_with_emptying_secondary_map_removes_key() {
        let mut set_ = Set::new();
        set_.insert(10, 100);
        set_.insert(10, 200);
        assert!(set_.has_multiple_entries(&10));
        // This removes 100 from the primary map and promotes 200, which empties
        // the secondary map for key 10, so the key is removed from it.
        assert!(set_.remove(&10, &100));
        assert_eq!(1, set_.size());
        assert_eq!(vec![200], sorted(set_.find(&10)));
        assert!(!set_.has_multiple_entries(&10));
    }

    #[test]
    fn try_get_single_sub_key() {
        let mut set_ = Set::new();
        assert_eq!(set_.try_get_single_sub_key(&10), None);
        assert!(set_.insert(10, 100));
        assert_eq!(set_.try_get_single_sub_key(&10), Some(100));
        assert!(set_.insert(10, 200));
        assert_eq!(set_.try_get_single_sub_key(&10), None);
        assert!(set_.remove(&10, &200));
        assert_eq!(set_.try_get_single_sub_key(&10), Some(100));
        assert!(set_.remove(&10, &100));
        assert_eq!(set_.try_get_single_sub_key(&10), None);
    }

    #[derive(Clone, Debug, PartialEq)]
    struct TestEntry {
        id: i64,
        data: String,
    }

    struct TestEntryTraits;

    impl IndexedPairTraits<i64, TestEntry> for TestEntryTraits {
        fn get_sub_key(entry: &TestEntry) -> &i64 {
            &entry.id
        }
    }

    type MapSet = IndexedPairSet<i32, i64, TestEntry, TestEntryTraits>;

    fn entry(id: i64, data: &str) -> TestEntry {
        TestEntry {
            id,
            data: data.to_string(),
        }
    }

    #[test]
    fn map_behavior() {
        let mut map = MapSet::new();
        assert!(map.insert(1, entry(100, "first")));
        assert!(map.insert(1, entry(200, "second")));
        assert_eq!(2, map.size());
        let e = map.get_mut(&1, &100);
        let Some(e) = e else {
            panic!("the entry should exist");
        };
        assert_eq!(e.data, "first");
        e.data = "updated".to_string();
        assert_eq!(map.get(&1, &100).map(|e| e.data.as_str()), Some("updated"));
        assert!(!map.insert(1, entry(100, "duplicate id")));
        assert_eq!(2, map.size());
    }

    #[test]
    fn for_each() {
        let mut map = MapSet::new();
        map.insert(1, entry(100, "a"));
        map.insert(1, entry(200, "b"));
        map.insert(2, entry(300, "c"));
        let mut results = Vec::new();
        map.for_each(|_key, entry| results.push(entry.data.clone()));
        results.sort();
        assert_eq!(results, vec!["a", "b", "c"]);
    }
}
