// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `services/network/shared_dictionary/shared_dictionary_cache.h` and
//! `.cc`: a least-recently-used cache of shared dictionaries, keyed by a
//! token.
//!
//! `base::LRUCache` is not in a crate that this crate can use (the one in
//! `net-http-s3` is private), so [`LruCache`] below has the same behaviour for
//! `Get`, `Put` and `Clear`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::token::UnguessableToken;
use chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination;
use net_device_bound_sessions_s1::shared_dictionary::SharedDictionary;
use services_network_s6::features;

/// `base::LRUCache<K, V>` with a fixed maximum size and automatic eviction of
/// the least recent entry.
///
/// `get` and `put` make the entry the most recent one. `put` replaces the
/// value of a key that is already present.
struct LruCache<K: Ord + Clone, V> {
    /// Entries by recency stamp. A larger stamp is more recent.
    entries: BTreeMap<u64, (K, V)>,
    /// The stamp of each key.
    index: BTreeMap<K, u64>,
    /// The stamp that the next entry to become most recent gets.
    next_stamp: u64,
    max_size: usize,
}

impl<K: Ord + Clone, V> LruCache<K, V> {
    fn new(max_size: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            index: BTreeMap::new(),
            next_stamp: 0,
            max_size,
        }
    }

    fn stamp_front(&mut self) -> u64 {
        let stamp = self.next_stamp;
        self.next_stamp += 1;
        stamp
    }

    /// `Get`: the value of `key`, which becomes the most recent entry.
    fn get(&mut self, key: &K) -> Option<&V> {
        let old_stamp = *self.index.get(key)?;
        let stamp = self.stamp_front();
        let (key, value) = self.entries.remove(&old_stamp)?;
        self.index.insert(key.clone(), stamp);
        self.entries.insert(stamp, (key, value));
        self.entries.get(&stamp).map(|(_, value)| value)
    }

    /// `Put`: sets the value of `key` and makes it the most recent entry. The
    /// least recent entries are evicted if the size is over the maximum.
    fn put(&mut self, key: K, value: V) {
        if let Some(old_stamp) = self.index.remove(&key) {
            self.entries.remove(&old_stamp);
        }
        let stamp = self.stamp_front();
        self.index.insert(key.clone(), stamp);
        self.entries.insert(stamp, (key, value));
        while self.entries.len() > self.max_size {
            let Some((&oldest, _)) = self.entries.first_key_value() else {
                break;
            };
            if let Some((evicted, _)) = self.entries.remove(&oldest) {
                self.index.remove(&evicted);
            }
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }
}

/// A cache of shared dictionaries, used for documents and frames.
pub struct SharedDictionaryCache {
    /// The feature values that `Put` reads (`kSharedDictionaryCache` and
    /// `kSharedDictionaryCacheMaxSizeBytes`). The C++ reads them from the
    /// global feature list at each call.
    features: FeatureList,
    cache: LruCache<UnguessableToken, Rc<dyn SharedDictionary>>,
}

impl SharedDictionaryCache {
    /// The C++ constructor reads `kSharedDictionaryCacheSize` from the global
    /// feature list. Here the feature list is passed in.
    pub fn new(features: &FeatureList) -> Self {
        Self {
            features: features.clone(),
            cache: LruCache::new(features::SHARED_DICTIONARY_CACHE_SIZE.get(features)),
        }
    }

    /// Returns the dictionary of `cache_key`, or `None`.
    pub fn get(&mut self, cache_key: &UnguessableToken) -> Option<Rc<dyn SharedDictionary>> {
        self.cache.get(cache_key).cloned()
    }

    /// Puts `dictionary` in the cache. It is cached only if the feature is
    /// enabled, the dictionary is not bigger than the maximum size, and the
    /// request destination is a document or a frame.
    pub fn put(
        &mut self,
        cache_key: &UnguessableToken,
        destination: RequestDestination,
        dictionary: Rc<dyn SharedDictionary>,
    ) {
        if self.features.is_enabled(&features::SHARED_DICTIONARY_CACHE)
            && dictionary.size()
                <= features::SHARED_DICTIONARY_CACHE_MAX_SIZE_BYTES.get(&self.features)
            && matches!(
                destination,
                RequestDestination::kDocument
                    | RequestDestination::kFrame
                    | RequestDestination::kIframe
            )
        {
            self.cache.put(*cache_key, dictionary);
        }
    }

    /// Removes all dictionaries.
    pub fn clear(&mut self) {
        self.cache.clear();
    }
}
