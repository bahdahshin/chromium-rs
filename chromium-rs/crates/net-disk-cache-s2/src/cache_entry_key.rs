// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/cache_entry_key.h` and `.cc`.
//!
//! The C++ class reads the global feature list when it is built. Here the
//! feature state is passed to the constructor, and `Default` uses the default
//! feature state.
//!
//! The C++ `CHECK`s on `kRendererAccessibleHttpCache` run when the accessor is
//! called. Here the state is stored when the key is built, so the accessor
//! checks the stored state.
//!
//! `base::PersistentHash` is the SuperFastHash of `base/third_party`. It is
//! written here, since no crate has it. The C++ `NOTREACHED` for more than
//! `INT_MAX` bytes is not checked.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use net_base_s3::features::RENDERER_ACCESSIBLE_HTTP_CACHE;
use net_http_s5::http_cache::get_resource_url_from_http_cache_key;

use crate::sql_backend_aliases::{CacheEntryKeyHash, SqlSharedCacheUrlHash};

/// `base::PersistentHash` of `base/hash/hash.cc`: SuperFastHash.
fn persistent_hash(data: &[u8]) -> u32 {
    if data.is_empty() {
        return 0;
    }
    // Reads a 16-bit little-endian value from the first two bytes of `b`.
    fn get16(b: &[u8]) -> u32 {
        let lo = u32::from(b.first().copied().unwrap_or(0));
        let hi = u32::from(b.get(1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    let mut hash = data.len() as u32;
    let mut chunks = data.chunks_exact(4);
    for chunk in &mut chunks {
        hash = hash.wrapping_add(get16(chunk));
        let tmp = (get16(chunk.get(2..).unwrap_or(&[])) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }
    // Handle the end of the data.
    let rem = chunks.remainder();
    match rem.len() {
        3 => {
            hash = hash.wrapping_add(get16(rem));
            hash ^= hash << 16;
            let last = rem.get(2).copied().unwrap_or(0) as i8 as i32 as u32;
            hash ^= last << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(rem));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            let first = rem.first().copied().unwrap_or(0) as i8 as i32 as u32;
            hash = hash.wrapping_add(first);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    // Force avalanching of the final 127 bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

/// The data that the keys share: `CacheEntryKey::Data`.
#[derive(Debug)]
struct Data {
    key: String,
    hash: CacheEntryKeyHash,
    /// The part of `key` that is the resource URL. Empty unless the feature is
    /// enabled.
    resource_url: Range<usize>,
    resource_url_hash: SqlSharedCacheUrlHash,
    /// The state of `kRendererAccessibleHttpCache` when the key was built.
    renderer_accessible: bool,
}

/// `CacheEntryKey`: a cache key, with its hash. Clones share the data.
#[derive(Clone, Debug)]
pub struct CacheEntryKey {
    data: Rc<Data>,
}

impl Default for CacheEntryKey {
    /// `CacheEntryKey()`: the empty key, with the default feature state.
    fn default() -> Self {
        Self::new(String::new(), &FeatureList::default())
    }
}

impl CacheEntryKey {
    /// `CacheEntryKey::HashFromString`.
    pub fn hash_from_string(str: &str) -> CacheEntryKeyHash {
        CacheEntryKeyHash(persistent_hash(str.as_bytes()) as i32)
    }

    /// `CacheEntryKey(std::string str)`. `features` is the state of the feature
    /// list at the time of the call.
    pub fn new(key: String, features: &FeatureList) -> Self {
        let renderer_accessible = features.is_enabled(&RENDERER_ACCESSIBLE_HTTP_CACHE);
        let resource_url = if renderer_accessible {
            resource_url_range(&key)
        } else {
            0..0
        };
        let resource_url_hash = if renderer_accessible {
            let url_bytes = key.as_bytes().get(resource_url.clone()).unwrap_or(&[]);
            SqlSharedCacheUrlHash(persistent_hash(url_bytes) as i32)
        } else {
            SqlSharedCacheUrlHash::default()
        };
        let hash = Self::hash_from_string(&key);
        Self {
            data: Rc::new(Data {
                key,
                hash,
                resource_url,
                resource_url_hash,
                renderer_accessible,
            }),
        }
    }

    /// `string()`: the key.
    pub fn string(&self) -> &str {
        &self.data.key
    }

    /// `hash()`.
    pub fn hash(&self) -> CacheEntryKeyHash {
        self.data.hash
    }

    /// `resource_url()`. Only valid when `kRendererAccessibleHttpCache` was
    /// enabled when the key was built.
    ///
    /// # Panics
    ///
    /// Panics if that feature was not enabled, as the C++ `CHECK` does.
    pub fn resource_url(&self) -> &str {
        assert!(
            self.data.renderer_accessible,
            "kRendererAccessibleHttpCache must be enabled"
        );
        self.data
            .key
            .get(self.data.resource_url.clone())
            .unwrap_or("")
    }

    /// `resource_url_hash()`.
    ///
    /// # Panics
    ///
    /// Panics if `kRendererAccessibleHttpCache` was not enabled, as the C++
    /// `CHECK` does.
    pub fn resource_url_hash(&self) -> SqlSharedCacheUrlHash {
        assert!(
            self.data.renderer_accessible,
            "kRendererAccessibleHttpCache must be enabled"
        );
        self.data.resource_url_hash
    }
}

/// The byte range of the resource URL inside `key`, as returned by
/// `HttpCache::GetResourceURLFromHttpCacheKey`, which returns a part of `key`.
fn resource_url_range(key: &str) -> Range<usize> {
    let url = get_resource_url_from_http_cache_key(key.as_bytes());
    if url.is_empty() {
        return 0..0;
    }
    let start = (url.as_ptr() as usize).wrapping_sub(key.as_ptr() as usize);
    let end = start.saturating_add(url.len());
    if end > key.len() {
        return 0..0;
    }
    start..end
}

impl PartialEq for CacheEntryKey {
    /// `operator==`: the same data, or the same hash and string.
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
            || (self.hash() == other.hash() && self.string() == other.string())
    }
}

impl Eq for CacheEntryKey {}

impl PartialOrd for CacheEntryKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CacheEntryKey {
    /// `operator<`: a key is less when it has other data and a smaller string.
    fn cmp(&self, other: &Self) -> Ordering {
        if Rc::ptr_eq(&self.data, &other.data) {
            return Ordering::Equal;
        }
        self.string().cmp(other.string())
    }
}

impl Hash for CacheEntryKey {
    /// `std::hash<CacheEntryKey>`: the hash value.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash().0.hash(state);
    }
}

#[cfg(test)]
#[path = "cache_entry_key_tests.rs"]
mod tests;
