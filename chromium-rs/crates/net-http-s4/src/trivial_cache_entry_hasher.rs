// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/trivial_cache_entry_hasher.{h,cc}`.
//!
//! `CacheEntryHasher` is the base class of this file. It is declared in
//! `net/disk_cache/cache_entry_hasher.h`, which is not ported, so the
//! interface is here.

/// `disk_cache::CacheEntryHasher`: maps a cache key to a 64-bit hash key.
pub trait CacheEntryHasher {
    /// `GetEntryHashKey`. The key may hold any bytes.
    fn get_entry_hash_key(&self, key: &[u8]) -> u64;
}

/// `simple_util::GetEntryHashKey`. It is in `net/disk_cache/simple/`, which
/// is not ported. It uses a cryptographic hash, so the caller supplies it.
pub trait SimpleEntryHashKey {
    /// The hash key of `key`, as `simple_util::GetEntryHashKey` gives it.
    fn get_entry_hash_key(&self, key: &[u8]) -> u64;
}

/// `disk_cache::TrivialCacheEntryHasher`. It gives the hash key as
/// `simple_util::GetEntryHashKey` does.
#[derive(Debug)]
pub struct TrivialCacheEntryHasher<H: SimpleEntryHashKey> {
    hash: H,
}

impl<H: SimpleEntryHashKey> TrivialCacheEntryHasher<H> {
    /// `TrivialCacheEntryHasher()`. The C++ hasher calls
    /// `simple_util::GetEntryHashKey`, which is passed in here.
    pub fn new(hash: H) -> Self {
        Self { hash }
    }
}

impl<H: SimpleEntryHashKey> CacheEntryHasher for TrivialCacheEntryHasher<H> {
    fn get_entry_hash_key(&self, key: &[u8]) -> u64 {
        self.hash.get_entry_hash_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test double: the sum of the bytes. It is not the real hash.
    struct SumHash;

    impl SimpleEntryHashKey for SumHash {
        fn get_entry_hash_key(&self, key: &[u8]) -> u64 {
            key.iter().map(|b| u64::from(*b)).sum()
        }
    }

    #[test]
    fn delegates_to_the_simple_hash() {
        let hasher = TrivialCacheEntryHasher::new(SumHash);
        assert_eq!(6, hasher.get_entry_hash_key(&[1, 2, 3]));
        assert_eq!(0, hasher.get_entry_hash_key(b""));
    }
}
