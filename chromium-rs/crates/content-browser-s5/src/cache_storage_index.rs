// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/cache_storage/cache_storage_index`: the index of the caches
//! of one origin, in their order, with the size and the padding of each cache.
//!
//! Cache names are UTF-16 code units, as `std::u16string` is in C++, so that any
//! name that the C++ accepts is kept exactly. Sizes are byte counts, and `None`
//! stands for `std::nullopt`.
//!
//! The C++ keeps a list and a map to its iterators. Here the list is a `Vec`,
//! and a lookup is a search by name. The order and the results are the same.
//! The doomed cache is kept in its own field, and `after_doomed` is the index
//! that the doomed cache had in the list, which is where it returns.

/// `CacheStorageIndex::CacheMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheMetadata {
    /// The name of the cache.
    pub name: Vec<u16>,
    /// The size of the cache in bytes, if it is known.
    pub size: Option<u64>,
    /// The padding of the cache in bytes, if it is known.
    pub padding: Option<u64>,
    /// The padding version. The C++ constructor does not set it, so it is zero
    /// here until it is set.
    pub padding_version: i32,
}

impl CacheMetadata {
    /// `CacheMetadata(name, size, padding)`.
    pub fn new(name: Vec<u16>, size: Option<u64>, padding: Option<u64>) -> Self {
        Self {
            name,
            size,
            padding,
            padding_version: 0,
        }
    }
}

/// `content::CacheStorageIndex`.
#[derive(Debug)]
pub struct CacheStorageIndex {
    /// `ordered_cache_metadata_`.
    ordered_cache_metadata: Vec<CacheMetadata>,
    /// `storage_size_`: the sum of the sizes, once it is computed.
    storage_size: Option<u64>,
    /// `storage_padding_`: the sum of the paddings, once it is computed.
    storage_padding: Option<u64>,
    /// `doomed_cache_metadata_`.
    doomed_cache_metadata: CacheMetadata,
    /// `after_doomed_cache_metadata_`: the index of the cache that followed the
    /// doomed cache, which is where the doomed cache goes back.
    after_doomed_cache_metadata: usize,
    /// `has_doomed_cache_`.
    has_doomed_cache: bool,
}

impl Default for CacheStorageIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl CacheStorageIndex {
    /// `CacheStorageIndex()`.
    pub fn new() -> Self {
        let mut index = Self {
            ordered_cache_metadata: Vec::new(),
            storage_size: None,
            storage_padding: None,
            doomed_cache_metadata: CacheMetadata::new(Vec::new(), None, None),
            after_doomed_cache_metadata: 0,
            has_doomed_cache: false,
        };
        index.clear_doomed_cache();
        index
    }

    /// `operator=(CacheStorageIndex&& rhs)`: takes the caches and the sizes of
    /// `rhs`, which loses them.
    ///
    /// # Panics
    ///
    /// Panics while a cache is doomed, as the C++ `CHECK` does.
    pub fn assign_from(&mut self, rhs: &mut CacheStorageIndex) {
        assert!(!self.has_doomed_cache, "a cache is doomed");
        self.ordered_cache_metadata = std::mem::take(&mut rhs.ordered_cache_metadata);
        self.storage_size = rhs.storage_size;
        self.storage_padding = rhs.storage_padding;
        rhs.storage_size = None;
        rhs.storage_padding = None;
    }

    /// `Insert(cache_metadata)`: adds a cache at the end.
    ///
    /// # Panics
    ///
    /// Panics while a cache is doomed, as the C++ `CHECK` does.
    pub fn insert(&mut self, cache_metadata: CacheMetadata) {
        assert!(!self.has_doomed_cache, "a cache is doomed");
        debug_assert!(self.find(&cache_metadata.name).is_none());
        self.ordered_cache_metadata.push(cache_metadata);
        self.storage_size = None;
        self.storage_padding = None;
    }

    /// `Delete(cache_name)`: removes a cache.
    ///
    /// # Panics
    ///
    /// Panics while a cache is doomed, or when the cache is not in the index, as
    /// the C++ `CHECK`s do.
    pub fn delete(&mut self, cache_name: &[u16]) {
        assert!(!self.has_doomed_cache, "a cache is doomed");
        let index = self.find(cache_name);
        let Some(index) = index else {
            panic!("the cache to delete is not in the index");
        };
        self.ordered_cache_metadata.remove(index);
        self.storage_size = None;
        self.storage_padding = None;
    }

    /// `SetCacheSize(cache_name, size)`: returns whether the size changed.
    ///
    /// # Panics
    ///
    /// Panics when the doomed cache is named, as the C++ `CHECK_NE` does.
    pub fn set_cache_size(&mut self, cache_name: &[u16], size: Option<u64>) -> bool {
        if self.has_doomed_cache {
            assert_ne!(cache_name, self.doomed_cache_metadata.name.as_slice());
        }
        let Some(index) = self.find(cache_name) else {
            return false;
        };
        let entry = &mut self.ordered_cache_metadata[index];
        if entry.size == size {
            return false;
        }
        entry.size = size;
        self.storage_size = None;
        true
    }

    /// `GetMetadata(cache_name)`: the metadata of a cache in the index.
    pub fn get_metadata(&self, cache_name: &[u16]) -> Option<&CacheMetadata> {
        self.find(cache_name)
            .map(|index| &self.ordered_cache_metadata[index])
    }

    /// `GetCacheSizeForTesting(cache_name)`: the size, which is `None` when the
    /// cache is not in the index or its size is not known.
    pub fn get_cache_size_for_testing(&self, cache_name: &[u16]) -> Option<u64> {
        self.get_metadata(cache_name).and_then(|entry| entry.size)
    }

    /// `SetCachePadding(cache_name, padding)`: returns whether the padding changed.
    pub fn set_cache_padding(&mut self, cache_name: &[u16], padding: Option<u64>) -> bool {
        debug_assert!(
            !self.has_doomed_cache || cache_name != self.doomed_cache_metadata.name.as_slice(),
            "setting the padding of a doomed cache"
        );
        let Some(index) = self.find(cache_name) else {
            return false;
        };
        let entry = &mut self.ordered_cache_metadata[index];
        if entry.padding == padding {
            return false;
        }
        entry.padding = padding;
        self.storage_padding = None;
        true
    }

    /// `GetCachePaddingForTesting(cache_name)`: the padding, which is `None` when
    /// the cache is not in the index or its padding is not known.
    pub fn get_cache_padding_for_testing(&self, cache_name: &[u16]) -> Option<u64> {
        self.get_metadata(cache_name)
            .and_then(|entry| entry.padding)
    }

    /// `ordered_cache_metadata()`: the caches in their order.
    pub fn ordered_cache_metadata(&self) -> &[CacheMetadata] {
        &self.ordered_cache_metadata
    }

    /// `num_entries()`: the number of caches in the index.
    pub fn num_entries(&self) -> usize {
        self.ordered_cache_metadata.len()
    }

    /// `GetPaddedStorageSize()`: the size plus the padding of all caches, once
    /// every size and padding is known.
    pub fn get_padded_storage_size(&mut self) -> Option<u64> {
        if self.storage_size.is_none() {
            self.update_storage_size();
        }
        if self.storage_padding.is_none() {
            self.calculate_storage_padding();
        }
        match (self.storage_size, self.storage_padding) {
            (Some(size), Some(padding)) => Some(size.saturating_add(padding)),
            _ => None,
        }
    }

    /// `UpdateStorageSize()`: the sum of the sizes, if every size is known.
    fn update_storage_size(&mut self) {
        self.storage_size = None;
        let mut storage_size: u64 = 0;
        for info in &self.ordered_cache_metadata {
            let Some(size) = info.size else {
                return;
            };
            storage_size = storage_size.saturating_add(size);
        }
        self.storage_size = Some(storage_size);
    }

    /// `CalculateStoragePadding()`: the sum of the paddings, if every padding is
    /// known.
    fn calculate_storage_padding(&mut self) {
        self.storage_padding = None;
        let mut storage_padding: u64 = 0;
        for info in &self.ordered_cache_metadata {
            let Some(padding) = info.padding else {
                return;
            };
            storage_padding = storage_padding.saturating_add(padding);
        }
        self.storage_padding = Some(storage_padding);
    }

    /// `DoomCache(cache_name)`: takes a cache out of the index, until it is
    /// finalized or restored.
    ///
    /// # Panics
    ///
    /// Panics while a cache is doomed, or when the cache is not in the index, as
    /// the C++ `CHECK`s do.
    pub fn doom_cache(&mut self, cache_name: &[u16]) {
        assert!(!self.has_doomed_cache, "a cache is doomed");
        let Some(index) = self.find(cache_name) else {
            panic!("the cache to doom is not in the index");
        };
        self.doomed_cache_metadata = self.ordered_cache_metadata.remove(index);
        self.after_doomed_cache_metadata = index;
        self.storage_size = None;
        self.storage_padding = None;
        self.has_doomed_cache = true;
    }

    /// `FinalizeDoomedCache()`: the doomed cache is gone for good.
    ///
    /// # Panics
    ///
    /// Panics when no cache is doomed, as the C++ `CHECK` does.
    pub fn finalize_doomed_cache(&mut self) {
        assert!(self.has_doomed_cache, "no cache is doomed");
        self.clear_doomed_cache();
    }

    /// `RestoreDoomedCache()`: puts the doomed cache back where it was.
    ///
    /// # Panics
    ///
    /// Panics when no cache is doomed, as the C++ `CHECK` does.
    pub fn restore_doomed_cache(&mut self) {
        assert!(self.has_doomed_cache, "no cache is doomed");
        let restored = std::mem::replace(
            &mut self.doomed_cache_metadata,
            CacheMetadata::new(Vec::new(), None, None),
        );
        let position = self
            .after_doomed_cache_metadata
            .min(self.ordered_cache_metadata.len());
        self.ordered_cache_metadata.insert(position, restored);
        self.after_doomed_cache_metadata = self.ordered_cache_metadata.len();
        self.storage_size = None;
        self.storage_padding = None;
        self.clear_doomed_cache();
    }

    /// `ClearDoomedCache()`: forgets the doomed cache.
    fn clear_doomed_cache(&mut self) {
        self.doomed_cache_metadata.name.clear();
        self.after_doomed_cache_metadata = self.ordered_cache_metadata.len();
        self.has_doomed_cache = false;
    }

    /// The index of the cache with `name` in the order, if it is there.
    fn find(&self, name: &[u16]) -> Option<usize> {
        self.ordered_cache_metadata
            .iter()
            .position(|entry| entry.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lone high surrogate, which is not valid UTF-16 on its own.
    const UNICODE_HIGH_SURROGATE: u16 = 0xD800;

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// `CacheMetadata(name, size, padding)` with the sizes known.
    fn entry(name: &str, size: u64, padding: u64) -> CacheMetadata {
        CacheMetadata::new(u16s(name), Some(size), Some(padding))
    }

    /// The three caches of most tests: foo, bar and baz.
    fn three_caches() -> CacheStorageIndex {
        let mut index = CacheStorageIndex::new();
        index.insert(entry("foo", 12, 2));
        index.insert(entry("bar", 19, 3));
        index.insert(entry("baz", 1000, 4));
        index
    }

    #[test]
    fn test_default_constructor() {
        let index = CacheStorageIndex::new();
        assert_eq!(0, index.num_entries());
        assert!(index.ordered_cache_metadata().is_empty());
        assert_eq!(Some(0), CacheStorageIndex::new().get_padded_storage_size());
    }

    #[test]
    fn unknown_size_and_padding() {
        let mut index = CacheStorageIndex::new();
        index.insert(CacheMetadata::new(u16s("foo"), None, Some(2)));
        assert_eq!(None, index.get_padded_storage_size());
        assert!(index.set_cache_size(&u16s("foo"), Some(12)));
        assert_eq!(Some(14), index.get_padded_storage_size());
        assert!(index.set_cache_padding(&u16s("foo"), None));
        assert_eq!(None, index.get_padded_storage_size());
        assert!(!index.set_cache_padding(&u16s("foo"), None));
        index.doom_cache(&u16s("foo"));
        assert_eq!(Some(0), index.get_padded_storage_size());
        index.restore_doomed_cache();
        assert_eq!(None, index.get_padded_storage_size());
        assert!(index.set_cache_size(&u16s("foo"), None));
        assert!(!index.set_cache_size(&u16s("foo"), None));
        assert!(index.set_cache_padding(&u16s("foo"), Some(0)));
        assert_eq!(None, index.get_padded_storage_size());
        assert!(index.set_cache_size(&u16s("foo"), Some(0)));
        assert_eq!(Some(0), index.get_padded_storage_size());
    }

    #[test]
    fn large_size_and_padding() {
        let gib = 1u64 << 30;
        let mut index = CacheStorageIndex::new();
        index.insert(CacheMetadata::new(
            u16s("foo"),
            Some(3 * gib),
            Some(4 * gib),
        ));
        assert_eq!(Some(7 * gib), index.get_padded_storage_size());
        assert!(index.set_cache_size(&u16s("foo"), Some(5 * gib)));
        assert_eq!(Some(9 * gib), index.get_padded_storage_size());
    }

    #[test]
    fn test_set_cache_size() {
        let mut index = CacheStorageIndex::new();
        index.insert(entry("foo", 12, 2));
        index.insert(entry("bar", 19, 3));
        index.insert(entry("baz", 1000, 4));
        assert_eq!(3, index.num_entries());
        assert_eq!(3, index.ordered_cache_metadata().len());
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 1000 + 4),
            index.get_padded_storage_size()
        );
        assert!(index.set_cache_size(&u16s("baz"), Some(2000)));
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 2000 + 4),
            index.get_padded_storage_size()
        );
        assert!(!index.set_cache_size(&u16s("baz"), Some(2000)));
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 2000 + 4),
            index.get_padded_storage_size()
        );
        assert_eq!(Some(2000), index.get_cache_size_for_testing(&u16s("baz")));
        assert_eq!(
            None,
            index.get_cache_size_for_testing(&u16s("<not-present>"))
        );
    }

    #[test]
    fn test_set_cache_padding() {
        let mut index = three_caches();
        assert_eq!(3, index.num_entries());
        assert_eq!(3, index.ordered_cache_metadata().len());
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 1000 + 4),
            index.get_padded_storage_size()
        );
        assert!(index.set_cache_padding(&u16s("baz"), Some(80)));
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 1000 + 80),
            index.get_padded_storage_size()
        );
        assert!(!index.set_cache_padding(&u16s("baz"), Some(80)));
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 1000 + 80),
            index.get_padded_storage_size()
        );
        assert_eq!(Some(80), index.get_cache_padding_for_testing(&u16s("baz")));
        assert_eq!(
            None,
            index.get_cache_padding_for_testing(&u16s("<not-present>"))
        );
    }

    #[test]
    fn test_doom_cache() {
        let mut index = three_caches();
        assert_eq!(3, index.num_entries());
        assert_eq!(3, index.ordered_cache_metadata().len());
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 1000 + 4),
            index.get_padded_storage_size()
        );
        index.doom_cache(&u16s("bar"));
        assert_eq!(2, index.num_entries());
        assert_eq!(2, index.ordered_cache_metadata().len());
        assert_eq!(Some(12 + 2 + 1000 + 4), index.get_padded_storage_size());
        index.restore_doomed_cache();
        assert_eq!(3, index.num_entries());
        assert_eq!(3, index.ordered_cache_metadata().len());
        let names: Vec<Vec<u16>> = index
            .ordered_cache_metadata()
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        assert_eq!(vec![u16s("foo"), u16s("bar"), u16s("baz")], names);
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 1000 + 4),
            index.get_padded_storage_size()
        );
        index.doom_cache(&u16s("foo"));
        assert_eq!(2, index.num_entries());
        assert_eq!(2, index.ordered_cache_metadata().len());
        assert_eq!(Some(19 + 3 + 1000 + 4), index.get_padded_storage_size());
        index.finalize_doomed_cache();
        assert_eq!(2, index.num_entries());
        assert_eq!(2, index.ordered_cache_metadata().len());
        assert_eq!(Some(19 + 3 + 1000 + 4), index.get_padded_storage_size());
    }

    #[test]
    fn test_delete() {
        let mut index = CacheStorageIndex::new();
        index.insert(entry("bar", 19, 2));
        index.insert(entry("foo", 12, 3));
        index.insert(entry("baz", 1000, 4));
        assert_eq!(3, index.num_entries());
        assert_eq!(3, index.ordered_cache_metadata().len());
        assert_eq!(
            Some(19 + 2 + 12 + 3 + 1000 + 4),
            index.get_padded_storage_size()
        );
        {
            let order = index.ordered_cache_metadata();
            assert_eq!(
                (u16s("bar"), Some(19), Some(2)),
                (order[0].name.clone(), order[0].size, order[0].padding)
            );
            assert_eq!(
                (u16s("foo"), Some(12), Some(3)),
                (order[1].name.clone(), order[1].size, order[1].padding)
            );
            assert_eq!(
                (u16s("baz"), Some(1000), Some(4)),
                (order[2].name.clone(), order[2].size, order[2].padding)
            );
        }
        index.delete(&u16s("bar"));
        assert_eq!(2, index.num_entries());
        assert_eq!(2, index.ordered_cache_metadata().len());
        assert_eq!(Some(12 + 3 + 1000 + 4), index.get_padded_storage_size());
        {
            let order = index.ordered_cache_metadata();
            assert_eq!(
                (u16s("foo"), Some(12), Some(3)),
                (order[0].name.clone(), order[0].size, order[0].padding)
            );
            assert_eq!(
                (u16s("baz"), Some(1000), Some(4)),
                (order[1].name.clone(), order[1].size, order[1].padding)
            );
        }
        index.delete(&u16s("baz"));
        assert_eq!(1, index.num_entries());
        assert_eq!(1, index.ordered_cache_metadata().len());
        assert_eq!(Some(12 + 3), index.get_padded_storage_size());
        let order = index.ordered_cache_metadata();
        assert_eq!(
            (u16s("foo"), Some(12), Some(3)),
            (order[0].name.clone(), order[0].size, order[0].padding)
        );
    }

    #[test]
    fn test_insert() {
        let index = three_caches();
        assert_eq!(3, index.num_entries());
        assert_eq!(3, index.ordered_cache_metadata().len());
        let mut index = index;
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 1000 + 4),
            index.get_padded_storage_size()
        );
    }

    #[test]
    fn test_move_operator() {
        let mut index = three_caches();
        let mut index2 = CacheStorageIndex::new();
        index2.assign_from(&mut index);
        assert_eq!(3, index2.num_entries());
        assert_eq!(3, index2.ordered_cache_metadata().len());
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 1000 + 4),
            index2.get_padded_storage_size()
        );
        assert_eq!(0, index.num_entries());
        assert!(index.ordered_cache_metadata().is_empty());
        assert_eq!(Some(0), index.get_padded_storage_size());
        let order = index2.ordered_cache_metadata();
        assert_eq!(
            (u16s("foo"), Some(12), Some(2)),
            (order[0].name.clone(), order[0].size, order[0].padding)
        );
        assert_eq!(
            (u16s("bar"), Some(19), Some(3)),
            (order[1].name.clone(), order[1].size, order[1].padding)
        );
        assert_eq!(
            (u16s("baz"), Some(1000), Some(4)),
            (order[2].name.clone(), order[2].size, order[2].padding)
        );
        assert_eq!(3, index2.num_entries());
        assert_eq!(3, index2.ordered_cache_metadata().len());
        assert_eq!(
            Some(12 + 2 + 19 + 3 + 1000 + 4),
            index2.get_padded_storage_size()
        );
    }

    #[test]
    fn test_invalid_cache_name() {
        let mut index = CacheStorageIndex::new();
        let mut invalid_utf16_name = u16s("bad");
        invalid_utf16_name.push(UNICODE_HIGH_SURROGATE);
        index.insert(CacheMetadata::new(
            invalid_utf16_name.clone(),
            Some(12),
            Some(2),
        ));
        assert_eq!(1, index.num_entries());
        assert_eq!(1, index.ordered_cache_metadata().len());
        assert_eq!(Some(12 + 2), index.get_padded_storage_size());
        let stored = &index.ordered_cache_metadata()[0];
        assert_eq!(invalid_utf16_name, stored.name);
        assert_eq!(Some(12), stored.size);
        assert_eq!(Some(2), stored.padding);
        assert!(index.set_cache_size(&invalid_utf16_name, Some(20)));
        assert_eq!(Some(20 + 2), index.get_padded_storage_size());
        assert!(index.set_cache_padding(&invalid_utf16_name, Some(5)));
        assert_eq!(Some(20 + 5), index.get_padded_storage_size());
        assert_eq!(
            Some(20),
            index.get_cache_size_for_testing(&invalid_utf16_name)
        );
        assert_eq!(
            Some(5),
            index.get_cache_padding_for_testing(&invalid_utf16_name)
        );
        index.delete(&invalid_utf16_name);
        assert_eq!(0, index.num_entries());
        assert_eq!(0, index.ordered_cache_metadata().len());
        assert_eq!(Some(0), index.get_padded_storage_size());
    }
}
