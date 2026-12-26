// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_persistent_store_in_memory_index.{h,cc}`: an
//! in-memory index of the cache entries, by key hash and resource id.
//!
//! The C++ `std::variant` of the two implementations is an enum here. The
//! `ResId32` implementation holds the resource ids that fit in 32 bits, and the
//! other one holds the rest. Each is either the plain index or the consolidated
//! one, which is chosen by the feature when the index is made.

use std::collections::HashMap;
use std::hash::Hash;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use net_base_s3::features::SQL_DISK_CACHE_CONSOLIDATED_IN_MEMORY_INDEX;
use net_disk_cache_s2::sql_backend_aliases::{
    CacheEntryKeyHash, MemoryEntryDataHints, SqlPersistentStoreResId,
};

use crate::sql::indexed_pair_set::{IndexedPairSet, IndexedPairTraits};

/// `ResId32`: a resource id that fits in 32 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ResId32(u32);

/// The resource id types of the two implementations.
trait ResIdKind: Copy + Eq + Hash {
    /// `SqlPersistentStoreResId(value())`: the id as the store's type.
    fn to_store_res_id(self) -> SqlPersistentStoreResId;
}

impl ResIdKind for ResId32 {
    fn to_store_res_id(self) -> SqlPersistentStoreResId {
        SqlPersistentStoreResId(i64::from(self.0))
    }
}

impl ResIdKind for SqlPersistentStoreResId {
    fn to_store_res_id(self) -> SqlPersistentStoreResId {
        self
    }
}

/// `SqlPersistentStoreInMemoryIndex::Metadata`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata {
    /// The approximate last used time. It is stored in seconds.
    pub last_used: Time,
    /// The approximate bytes usage. It is stored in 256-byte chunks.
    pub bytes_usage: u64,
    /// The hints of the entry.
    pub hints: MemoryEntryDataHints,
}

/// `base::Time::FromSecondsSinceUnixEpoch`.
fn time_from_seconds_since_unix_epoch(seconds: f64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs_f64(seconds)
}

/// `base::Time::InSecondsFSinceUnixEpoch`.
fn in_seconds_since_unix_epoch(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_secs_f64()
}

/// The maximum of `entry_size_256b_chunks`, which is a 30-bit field.
const MAX_ENTRY_SIZE_256B_CHUNKS: u32 = (1 << 30) - 1;

/// `Impl<ResIdType>`: the index without metadata. It keeps the hints of each
/// entry in a map from its resource id.
struct PlainImpl<R: ResIdKind> {
    hash_res_id_set: IndexedPairSet<CacheEntryKeyHash, R, R>,
    res_id_to_hints_map: HashMap<R, MemoryEntryDataHints>,
}

impl<R: ResIdKind> Default for PlainImpl<R> {
    fn default() -> Self {
        Self {
            hash_res_id_set: IndexedPairSet::new(),
            res_id_to_hints_map: HashMap::new(),
        }
    }
}

impl<R: ResIdKind> PlainImpl<R> {
    fn insert(&mut self, hash: CacheEntryKeyHash, res_id: R) -> bool {
        self.hash_res_id_set.insert(hash, res_id)
    }

    fn contains(&self, hash: CacheEntryKeyHash) -> bool {
        self.hash_res_id_set.contains(&hash)
    }

    fn remove(&mut self, hash: CacheEntryKeyHash, res_id: R) -> bool {
        if !self.hash_res_id_set.remove(&hash, &res_id) {
            return false;
        }
        self.res_id_to_hints_map.remove(&res_id);
        true
    }

    fn clear(&mut self) {
        self.hash_res_id_set.clear();
        self.res_id_to_hints_map.clear();
    }

    /// Updates the hints of the entry, if it is in the index.
    fn set_entry_data_hints(
        &mut self,
        hash: CacheEntryKeyHash,
        res_id: R,
        hints: MemoryEntryDataHints,
    ) {
        if self.hash_res_id_set.contains_pair(&hash, &res_id) {
            self.res_id_to_hints_map.insert(res_id, hints);
        }
    }

    /// The hints of the only entry of `hash`, if it has hints.
    fn get_entry_data_hints(&self, hash: CacheEntryKeyHash) -> Option<MemoryEntryDataHints> {
        let res_id = self.hash_res_id_set.try_get_single_sub_key(&hash)?;
        self.res_id_to_hints_map.get(&res_id).copied()
    }

    /// Appends the resource ids of the entries that have all of `hints_mask`.
    fn get_res_ids_with_hints(
        &self,
        hints_mask: MemoryEntryDataHints,
        out_res_ids: &mut Vec<SqlPersistentStoreResId>,
    ) {
        let mask_val = hints_mask.value();
        for (res_id, hints) in &self.res_id_to_hints_map {
            if (hints.value() & mask_val) == mask_val {
                out_res_ids.push(res_id.to_store_res_id());
            }
        }
    }

    fn len(&self) -> usize {
        self.hash_res_id_set.size()
    }
}

/// The entry of the consolidated index. The C++ bit-fields are kept in
/// `size_and_hints`: the low 30 bits are `entry_size_256b_chunks`, and the top
/// 2 bits are `hints`.
#[derive(Clone, Copy, Debug)]
struct ConsolidatedEntry<R> {
    res_id: R,
    /// The approximate time the entry was last used, in seconds since the UNIX
    /// epoch. This 32-bit value overflows after February 2106.
    last_used_time_seconds_since_epoch: u32,
    size_and_hints: u32,
}

impl<R: Copy> ConsolidatedEntry<R> {
    /// `entry_size_256b_chunks`: the total bytes usage in 256-byte chunks.
    fn entry_size_256b_chunks(&self) -> u32 {
        self.size_and_hints & MAX_ENTRY_SIZE_256B_CHUNKS
    }

    fn set_entry_size_256b_chunks(&mut self, chunks: u32) {
        self.size_and_hints = (self.size_and_hints & !MAX_ENTRY_SIZE_256B_CHUNKS)
            | (chunks & MAX_ENTRY_SIZE_256B_CHUNKS);
    }

    /// `hints`: 2 bits of `MemoryEntryDataHints`.
    fn hints(&self) -> u8 {
        (self.size_and_hints >> 30) as u8
    }

    fn set_hints(&mut self, hints: u8) {
        self.size_and_hints =
            (self.size_and_hints & MAX_ENTRY_SIZE_256B_CHUNKS) | ((u32::from(hints) & 0x3) << 30);
    }
}

/// `EntryTraits`: the sub-key of a consolidated entry is its resource id.
struct EntryTraits;

impl<R> IndexedPairTraits<R, ConsolidatedEntry<R>> for EntryTraits {
    fn get_sub_key(entry: &ConsolidatedEntry<R>) -> &R {
        &entry.res_id
    }
}

/// `ConsolidatedImpl<ResIdType>`: the index with the metadata of each entry.
struct ConsolidatedImpl<R: ResIdKind> {
    hash_res_id_map: IndexedPairSet<CacheEntryKeyHash, R, ConsolidatedEntry<R>, EntryTraits>,
}

impl<R: ResIdKind> Default for ConsolidatedImpl<R> {
    fn default() -> Self {
        Self {
            hash_res_id_map: IndexedPairSet::new(),
        }
    }
}

impl<R: ResIdKind> ConsolidatedImpl<R> {
    fn insert(&mut self, hash: CacheEntryKeyHash, res_id: R) -> bool {
        self.hash_res_id_map.insert(
            hash,
            ConsolidatedEntry {
                res_id,
                last_used_time_seconds_since_epoch: 0,
                size_and_hints: 0,
            },
        )
    }

    fn contains(&self, hash: CacheEntryKeyHash) -> bool {
        self.hash_res_id_map.contains(&hash)
    }

    fn remove(&mut self, hash: CacheEntryKeyHash, res_id: R) -> bool {
        self.hash_res_id_map.remove(&hash, &res_id)
    }

    fn clear(&mut self) {
        self.hash_res_id_map.clear();
    }

    /// Updates the hints of the entry. Hints that do not fit in 2 bits are
    /// ignored.
    fn set_entry_data_hints(
        &mut self,
        hash: CacheEntryKeyHash,
        res_id: R,
        hints: MemoryEntryDataHints,
    ) {
        if let Some(entry) = self.hash_res_id_map.get_mut(&hash, &res_id) {
            // Only accept hints that fit in 2 bits.
            if (hints.value() & !0x3) == 0 {
                entry.set_hints(hints.value());
            }
        }
    }

    /// The hints of the only entry of `hash`, if it has hints.
    fn get_entry_data_hints(&self, hash: CacheEntryKeyHash) -> Option<MemoryEntryDataHints> {
        let res_id = self.hash_res_id_map.try_get_single_sub_key(&hash)?;
        let entry = self.hash_res_id_map.get(&hash, &res_id)?;
        if entry.hints() != 0 {
            Some(MemoryEntryDataHints(entry.hints()))
        } else {
            None
        }
    }

    /// Appends the resource ids of the entries that have all of `hints_mask`,
    /// within its 2 bits.
    fn get_res_ids_with_hints(
        &self,
        hints_mask: MemoryEntryDataHints,
        out_res_ids: &mut Vec<SqlPersistentStoreResId>,
    ) {
        let mask_val = hints_mask.value() & 0x3;
        self.hash_res_id_map.for_each(|_hash, entry| {
            if (entry.hints() & mask_val) == mask_val {
                out_res_ids.push(entry.res_id.to_store_res_id());
            }
        });
    }

    /// Calls `fun` for each entry, with its hints.
    fn for_each<F>(&self, mut fun: F)
    where
        F: FnMut(CacheEntryKeyHash, SqlPersistentStoreResId, MemoryEntryDataHints),
    {
        self.hash_res_id_map.for_each(|hash, entry| {
            fun(
                *hash,
                entry.res_id.to_store_res_id(),
                MemoryEntryDataHints(entry.hints()),
            );
        });
    }

    /// Calls `fun` for each entry, with its metadata and hints.
    fn for_each_with_metadata<F>(&self, mut fun: F)
    where
        F: FnMut(CacheEntryKeyHash, SqlPersistentStoreResId, Time, u64, MemoryEntryDataHints),
    {
        self.hash_res_id_map.for_each(|hash, entry| {
            fun(
                *hash,
                entry.res_id.to_store_res_id(),
                time_from_seconds_since_unix_epoch(f64::from(
                    entry.last_used_time_seconds_since_epoch,
                )),
                u64::from(entry.entry_size_256b_chunks()) << 8,
                MemoryEntryDataHints(entry.hints()),
            );
        });
    }

    /// Sets the approximate last used time, and the usage if `bytes_usage` is
    /// set, of the entry.
    fn set_entry_last_used_and_usage(
        &mut self,
        hash: CacheEntryKeyHash,
        res_id: R,
        last_used: Time,
        bytes_usage: Option<u64>,
    ) {
        if let Some(entry) = self.hash_res_id_map.get_mut(&hash, &res_id) {
            // A value that does not fit in `uint32_t` saturates.
            entry.last_used_time_seconds_since_epoch =
                in_seconds_since_unix_epoch(last_used) as u32;
            if let Some(bytes_usage) = bytes_usage {
                let chunks = bytes_usage.wrapping_add(255) >> 8;
                let capped = chunks.min(u64::from(MAX_ENTRY_SIZE_256B_CHUNKS));
                entry.set_entry_size_256b_chunks(capped as u32);
            }
        }
    }

    fn get_entry_metadata_for_testing(
        &self,
        hash: CacheEntryKeyHash,
        res_id: R,
    ) -> Option<Metadata> {
        let entry = self.hash_res_id_map.get(&hash, &res_id)?;
        Some(Metadata {
            last_used: time_from_seconds_since_unix_epoch(f64::from(
                entry.last_used_time_seconds_since_epoch,
            )),
            bytes_usage: u64::from(entry.entry_size_256b_chunks()) << 8,
            hints: MemoryEntryDataHints(entry.hints()),
        })
    }

    fn len(&self) -> usize {
        self.hash_res_id_map.size()
    }
}

/// `std::variant<Impl<R>, ConsolidatedImpl<R>>`.
enum Variant<R: ResIdKind> {
    Plain(PlainImpl<R>),
    Consolidated(ConsolidatedImpl<R>),
}

impl<R: ResIdKind> Variant<R> {
    fn new(consolidated: bool) -> Self {
        if consolidated {
            Variant::Consolidated(ConsolidatedImpl::default())
        } else {
            Variant::Plain(PlainImpl::default())
        }
    }

    fn insert(&mut self, hash: CacheEntryKeyHash, res_id: R) -> bool {
        match self {
            Variant::Plain(i) => i.insert(hash, res_id),
            Variant::Consolidated(i) => i.insert(hash, res_id),
        }
    }

    fn contains(&self, hash: CacheEntryKeyHash) -> bool {
        match self {
            Variant::Plain(i) => i.contains(hash),
            Variant::Consolidated(i) => i.contains(hash),
        }
    }

    fn remove(&mut self, hash: CacheEntryKeyHash, res_id: R) -> bool {
        match self {
            Variant::Plain(i) => i.remove(hash, res_id),
            Variant::Consolidated(i) => i.remove(hash, res_id),
        }
    }

    fn clear(&mut self) {
        match self {
            Variant::Plain(i) => i.clear(),
            Variant::Consolidated(i) => i.clear(),
        }
    }

    fn set_entry_data_hints(
        &mut self,
        hash: CacheEntryKeyHash,
        res_id: R,
        hints: MemoryEntryDataHints,
    ) {
        match self {
            Variant::Plain(i) => i.set_entry_data_hints(hash, res_id, hints),
            Variant::Consolidated(i) => i.set_entry_data_hints(hash, res_id, hints),
        }
    }

    fn get_entry_data_hints(&self, hash: CacheEntryKeyHash) -> Option<MemoryEntryDataHints> {
        match self {
            Variant::Plain(i) => i.get_entry_data_hints(hash),
            Variant::Consolidated(i) => i.get_entry_data_hints(hash),
        }
    }

    fn get_res_ids_with_hints(
        &self,
        hints_mask: MemoryEntryDataHints,
        out_res_ids: &mut Vec<SqlPersistentStoreResId>,
    ) {
        match self {
            Variant::Plain(i) => i.get_res_ids_with_hints(hints_mask, out_res_ids),
            Variant::Consolidated(i) => i.get_res_ids_with_hints(hints_mask, out_res_ids),
        }
    }

    fn len(&self) -> usize {
        match self {
            Variant::Plain(i) => i.len(),
            Variant::Consolidated(i) => i.len(),
        }
    }

    fn consolidated(&self) -> Option<&ConsolidatedImpl<R>> {
        match self {
            Variant::Plain(_) => None,
            Variant::Consolidated(i) => Some(i),
        }
    }

    fn consolidated_mut(&mut self) -> Option<&mut ConsolidatedImpl<R>> {
        match self {
            Variant::Plain(_) => None,
            Variant::Consolidated(i) => Some(i),
        }
    }
}

/// `SqlPersistentStoreInMemoryIndex`: an in-memory index of the cache entries,
/// with fast lookups by hash and resource id.
///
/// A resource id that does not fit in 32 bits is kept in a second index, which
/// is made when the first such id is inserted.
pub struct SqlPersistentStoreInMemoryIndex {
    /// `impl32_`: the resource ids that fit in 32 bits.
    impl32: Variant<ResId32>,
    /// `impl64_`: the other resource ids. It is made on the first insert of one.
    impl64: Option<Variant<SqlPersistentStoreResId>>,
    /// `is_entry_metadata_ready_`.
    is_entry_metadata_ready: bool,
}

/// `ToResId32`: the id as `ResId32`, or `None` if it is negative or too large.
fn to_res_id32(res_id: SqlPersistentStoreResId) -> Option<ResId32> {
    if res_id.value() < 0 || res_id.value() > i64::from(u32::MAX) {
        return None;
    }
    u32::try_from(res_id.value()).ok().map(ResId32)
}

impl SqlPersistentStoreInMemoryIndex {
    /// `SqlPersistentStoreInMemoryIndex()`. The index is consolidated when
    /// `kSqlDiskCacheConsolidatedInMemoryIndex` is enabled in `features`.
    pub fn new(features: &FeatureList) -> Self {
        let consolidated = SQL_DISK_CACHE_CONSOLIDATED_IN_MEMORY_INDEX.get(features);
        Self {
            impl32: Variant::new(consolidated),
            impl64: None,
            is_entry_metadata_ready: false,
        }
    }

    /// `Insert(hash, res_id)`: returns false if the pair is already there.
    pub fn insert(&mut self, hash: CacheEntryKeyHash, res_id: SqlPersistentStoreResId) -> bool {
        if let Some(res_id_32) = to_res_id32(res_id) {
            return self.impl32.insert(hash, res_id_32);
        }
        if self.impl64.is_none() {
            self.impl64 = Some(Variant::new(self.is_consolidated_in_memory_index_enabled()));
        }
        match self.impl64.as_mut() {
            Some(impl64) => impl64.insert(hash, res_id),
            None => false,
        }
    }

    /// `Contains(hash)`: true if the hash is in either index.
    pub fn contains(&self, hash: CacheEntryKeyHash) -> bool {
        if self.impl32.contains(hash) {
            return true;
        }
        self.impl64
            .as_ref()
            .is_some_and(|impl64| impl64.contains(hash))
    }

    /// `Remove(hash, res_id)`: returns true if the pair was removed.
    pub fn remove(&mut self, hash: CacheEntryKeyHash, res_id: SqlPersistentStoreResId) -> bool {
        if let Some(res_id_32) = to_res_id32(res_id) {
            return self.impl32.remove(hash, res_id_32);
        }
        match self.impl64.as_mut() {
            Some(impl64) => impl64.remove(hash, res_id),
            None => false,
        }
    }

    /// `Clear()`: removes all entries, and the second index. The metadata is
    /// not ready after this.
    pub fn clear(&mut self) {
        self.impl32.clear();
        self.impl64 = None;
        self.is_entry_metadata_ready = false;
    }

    /// `SetEntryDataHints(hash, res_id, hints)`: updates the hints of the entry,
    /// if it is in the index.
    pub fn set_entry_data_hints(
        &mut self,
        hash: CacheEntryKeyHash,
        res_id: SqlPersistentStoreResId,
        hints: MemoryEntryDataHints,
    ) {
        if let Some(res_id_32) = to_res_id32(res_id) {
            self.impl32.set_entry_data_hints(hash, res_id_32, hints);
        } else if let Some(impl64) = self.impl64.as_mut() {
            impl64.set_entry_data_hints(hash, res_id, hints);
        }
    }

    /// `GetEntryDataHints(hash)`: the hints of the entry of `hash`, if the hash
    /// is in exactly one of the indexes and that entry has hints.
    pub fn get_entry_data_hints(&self, hash: CacheEntryKeyHash) -> Option<MemoryEntryDataHints> {
        let in_32 = self.impl32.contains(hash);
        let in_64 = self
            .impl64
            .as_ref()
            .is_some_and(|impl64| impl64.contains(hash));
        if in_32 && in_64 {
            return None;
        }
        if in_32 {
            return self.impl32.get_entry_data_hints(hash);
        }
        if in_64 {
            return self
                .impl64
                .as_ref()
                .and_then(|impl64| impl64.get_entry_data_hints(hash));
        }
        None
    }

    /// `GetResIdsWithHints(hints_mask)`: the resource ids of the entries that
    /// have all of `hints_mask`. The result is not sorted.
    pub fn get_res_ids_with_hints(
        &self,
        hints_mask: MemoryEntryDataHints,
    ) -> Vec<SqlPersistentStoreResId> {
        let mut res_ids = Vec::new();
        self.impl32.get_res_ids_with_hints(hints_mask, &mut res_ids);
        if let Some(impl64) = self.impl64.as_ref() {
            impl64.get_res_ids_with_hints(hints_mask, &mut res_ids);
        }
        res_ids
    }

    /// `size()`: the number of entries in both indexes.
    pub fn size(&self) -> usize {
        let size = self.impl32.len();
        match self.impl64.as_ref() {
            Some(impl64) => size + impl64.len(),
            None => size,
        }
    }

    /// `IsConsolidatedInMemoryIndexEnabled()`.
    pub fn is_consolidated_in_memory_index_enabled(&self) -> bool {
        self.impl32.consolidated().is_some()
    }

    /// `is_entry_metadata_ready()`: true if the metadata of all the entries is
    /// ready. Only used with the consolidated index.
    pub fn is_entry_metadata_ready(&self) -> bool {
        self.is_entry_metadata_ready
    }

    /// `SetEntryMetadataReady()`.
    ///
    /// # Panics
    ///
    /// If the consolidated index is not enabled, as the C++ `CHECK` fails.
    pub fn set_entry_metadata_ready(&mut self) {
        assert!(self.is_consolidated_in_memory_index_enabled());
        self.is_entry_metadata_ready = true;
    }

    /// `ForEach(fun)` with the hints of each entry. The first index is visited
    /// first.
    ///
    /// # Panics
    ///
    /// If the consolidated index is not enabled, as the C++ `CHECK` fails.
    pub fn for_each<F>(&self, mut fun: F)
    where
        F: FnMut(CacheEntryKeyHash, SqlPersistentStoreResId, MemoryEntryDataHints),
    {
        assert!(self.is_consolidated_in_memory_index_enabled());
        if let Some(impl32) = self.impl32.consolidated() {
            impl32.for_each(&mut fun);
        }
        if let Some(impl64) = self.impl64.as_ref().and_then(Variant::consolidated) {
            impl64.for_each(&mut fun);
        }
    }

    /// `ForEach(fun)` with the approximate metadata and the hints of each entry.
    ///
    /// # Panics
    ///
    /// If the consolidated index is not enabled, as the C++ `CHECK` fails.
    pub fn for_each_with_metadata<F>(&self, mut fun: F)
    where
        F: FnMut(CacheEntryKeyHash, SqlPersistentStoreResId, Time, u64, MemoryEntryDataHints),
    {
        assert!(self.is_consolidated_in_memory_index_enabled());
        if let Some(impl32) = self.impl32.consolidated() {
            impl32.for_each_with_metadata(&mut fun);
        }
        if let Some(impl64) = self.impl64.as_ref().and_then(Variant::consolidated) {
            impl64.for_each_with_metadata(&mut fun);
        }
    }

    /// `SetEntryLastUsedAndUsage(hash, res_id, last_used, bytes_usage)`. The
    /// usage is not changed when `bytes_usage` is `None`.
    ///
    /// # Panics
    ///
    /// If the consolidated index is not enabled, as the C++ `CHECK` fails.
    pub fn set_entry_last_used_and_usage(
        &mut self,
        hash: CacheEntryKeyHash,
        res_id: SqlPersistentStoreResId,
        last_used: Time,
        bytes_usage: Option<u64>,
    ) {
        assert!(self.is_consolidated_in_memory_index_enabled());
        if let Some(res_id_32) = to_res_id32(res_id) {
            if let Some(impl32) = self.impl32.consolidated_mut() {
                impl32.set_entry_last_used_and_usage(hash, res_id_32, last_used, bytes_usage);
            }
        } else if let Some(impl64) = self.impl64.as_mut().and_then(Variant::consolidated_mut) {
            impl64.set_entry_last_used_and_usage(hash, res_id, last_used, bytes_usage);
        }
    }

    /// `SetEntryLastUsed(hash, res_id, last_used)`: the usage is not changed.
    ///
    /// # Panics
    ///
    /// If the consolidated index is not enabled, as the C++ `CHECK` fails.
    pub fn set_entry_last_used(
        &mut self,
        hash: CacheEntryKeyHash,
        res_id: SqlPersistentStoreResId,
        last_used: Time,
    ) {
        self.set_entry_last_used_and_usage(hash, res_id, last_used, None);
    }

    /// `GetEntryMetadataForTesting(hash, res_id)`: the metadata of the entry, if
    /// it is in the index.
    ///
    /// # Panics
    ///
    /// If the consolidated index is not enabled, as the C++ `CHECK` fails.
    pub fn get_entry_metadata_for_testing(
        &self,
        hash: CacheEntryKeyHash,
        res_id: SqlPersistentStoreResId,
    ) -> Option<Metadata> {
        assert!(self.is_consolidated_in_memory_index_enabled());
        if let Some(res_id_32) = to_res_id32(res_id) {
            return self
                .impl32
                .consolidated()
                .and_then(|impl32| impl32.get_entry_metadata_for_testing(hash, res_id_32));
        }
        self.impl64
            .as_ref()
            .and_then(Variant::consolidated)
            .and_then(|impl64| impl64.get_entry_metadata_for_testing(hash, res_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s3::features::DISK_CACHE_BACKEND_EXPERIMENT;

    const HASH1: CacheEntryKeyHash = CacheEntryKeyHash(1);
    const RES_ID1: SqlPersistentStoreResId = SqlPersistentStoreResId(1);
    const HASH2: CacheEntryKeyHash = CacheEntryKeyHash(2);
    const RES_ID2: SqlPersistentStoreResId = SqlPersistentStoreResId(2);

    /// The resource id that does not fit in 32 bits.
    const RES_ID_LARGE_BASE: i64 = u32::MAX as i64;

    /// Makes an index for each value of the consolidated feature, as the
    /// parameterized C++ tests do.
    fn for_each_mode(mut check: impl FnMut(bool)) {
        for consolidated in [false, true] {
            check(consolidated);
        }
    }

    fn index(consolidated: bool) -> SqlPersistentStoreInMemoryIndex {
        let mut features = FeatureList::default();
        features.set_enabled(&DISK_CACHE_BACKEND_EXPERIMENT, true);
        features.set_param(
            &DISK_CACHE_BACKEND_EXPERIMENT,
            "SqlDiskCacheConsolidatedInMemoryIndex",
            if consolidated { "true" } else { "false" },
        );
        SqlPersistentStoreInMemoryIndex::new(&features)
    }

    #[test]
    fn insert() {
        for_each_mode(|c| {
            let mut index = index(c);
            assert!(index.insert(HASH1, RES_ID1));
            assert!(index.contains(HASH1));
        });
    }

    #[test]
    fn insert_duplicate_res_id() {
        for_each_mode(|c| {
            let mut index = index(c);
            assert!(index.insert(HASH1, RES_ID1));
            assert!(index.insert(HASH2, RES_ID1));
            assert!(index.contains(HASH1));
        });
    }

    #[test]
    fn insert_same_hash() {
        for_each_mode(|c| {
            let mut index = index(c);
            assert!(index.insert(HASH1, RES_ID1));
            assert!(index.insert(HASH1, RES_ID2));
            assert!(index.contains(HASH1));
        });
    }

    #[test]
    fn remove_with_hash_and_res_id() {
        for_each_mode(|c| {
            let mut index = index(c);
            index.insert(HASH1, RES_ID1);
            assert!(index.remove(HASH1, RES_ID1));
            assert!(!index.contains(HASH1));
        });
    }

    #[test]
    fn remove_with_res_id() {
        for_each_mode(|c| {
            let mut index = index(c);
            index.insert(HASH1, RES_ID1);
            assert!(index.remove(HASH1, RES_ID1));
            assert!(!index.contains(HASH1));
        });
    }

    #[test]
    fn remove_non_existent() {
        for_each_mode(|c| {
            let mut index = index(c);
            index.insert(HASH1, RES_ID1);
            assert!(!index.remove(HASH2, RES_ID2));
            assert!(!index.remove(HASH2, RES_ID1));
            assert!(!index.remove(HASH1, RES_ID2));
            assert!(index.contains(HASH1));
        });
    }

    #[test]
    fn clear() {
        for_each_mode(|c| {
            let mut index = index(c);
            index.insert(HASH1, RES_ID1);
            index.insert(HASH2, RES_ID2);
            index.clear();
            assert!(!index.contains(HASH1));
            assert!(!index.contains(HASH2));
        });
    }

    #[test]
    fn multiple_entries() {
        for_each_mode(|c| {
            let mut index = index(c);
            index.insert(HASH1, RES_ID1);
            index.insert(HASH2, RES_ID2);
            assert!(index.contains(HASH1));
            assert!(index.contains(HASH2));
            assert!(index.remove(HASH1, RES_ID1));
            assert!(!index.contains(HASH1));
            assert!(index.contains(HASH2));
            assert!(index.remove(HASH2, RES_ID2));
            assert!(!index.contains(HASH2));
        });
    }

    #[test]
    fn behaves_correctly_with_both_maps() {
        for_each_mode(|c| {
            let hash_large = CacheEntryKeyHash(3);
            let res_id_large = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 1);
            let mut index = index(c);
            // Add to the 32-bit map.
            assert!(index.insert(HASH1, RES_ID1));
            assert_eq!(1, index.size());
            assert!(index.contains(HASH1));
            // Add to the 64-bit map.
            assert!(index.insert(hash_large, res_id_large));
            assert_eq!(2, index.size());
            assert!(index.contains(hash_large));
            // Both entries are present.
            assert!(index.contains(HASH1));
            // Remove the entry from the 32-bit map.
            assert!(index.remove(HASH1, RES_ID1));
            assert_eq!(1, index.size());
            assert!(!index.contains(HASH1));
            // Removing the already removed entry fails.
            assert!(!index.remove(HASH1, RES_ID1));
            // It is possible to insert and remove the same entry again.
            assert!(index.insert(HASH1, RES_ID1));
            assert!(index.remove(HASH1, RES_ID1));
            // Remove the entry from the 64-bit map.
            assert!(index.remove(hash_large, res_id_large));
            assert_eq!(0, index.size());
            assert!(!index.remove(hash_large, res_id_large));
            // Add entries again.
            assert!(index.insert(HASH2, RES_ID2));
            assert!(index.insert(hash_large, res_id_large));
            assert_eq!(2, index.size());
            // Remove an entry from the 64-bit map.
            assert!(index.remove(hash_large, res_id_large));
            // Clear both maps.
            index.clear();
            assert_eq!(0, index.size());
            assert!(!index.contains(HASH2));
            assert!(!index.contains(hash_large));
        });
    }

    #[test]
    fn move_operations() {
        for_each_mode(|c| {
            // The move constructor.
            let mut index1 = index(c);
            index1.insert(HASH1, RES_ID1);
            index1.insert(HASH2, RES_ID2);
            let index2 = index1;
            assert!(index2.contains(HASH1));
            assert!(index2.contains(HASH2));
            assert_eq!(2, index2.size());
            // The move assignment.
            let index3 = index2;
            assert!(index3.contains(HASH1));
            assert!(index3.contains(HASH2));
            assert_eq!(2, index3.size());
        });
    }

    #[test]
    fn move_operations_with_res_id64() {
        for_each_mode(|c| {
            let hash_large = CacheEntryKeyHash(3);
            let res_id_large = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 1);
            let mut index1 = index(c);
            index1.insert(HASH1, RES_ID1);
            index1.insert(hash_large, res_id_large);
            let index2 = index1;
            assert!(index2.contains(HASH1));
            assert!(index2.contains(hash_large));
            assert_eq!(2, index2.size());
            let index3 = index2;
            assert!(index3.contains(HASH1));
            assert!(index3.contains(hash_large));
            assert_eq!(2, index3.size());
        });
    }

    #[test]
    fn entry_data_hints_one_entry_small() {
        for_each_mode(|c| {
            let mut index = index(c);
            let hints = MemoryEntryDataHints(1);
            assert!(index.insert(HASH1, RES_ID1));
            index.set_entry_data_hints(HASH1, RES_ID1, hints);
            assert_eq!(index.get_entry_data_hints(HASH1), Some(hints));
        });
    }

    #[test]
    fn entry_data_hints_one_entry_large() {
        for_each_mode(|c| {
            let mut index = index(c);
            let hash_large = CacheEntryKeyHash(3);
            let res_id_large = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 1);
            let hints = MemoryEntryDataHints(3);
            assert!(index.insert(hash_large, res_id_large));
            index.set_entry_data_hints(hash_large, res_id_large, hints);
            assert_eq!(index.get_entry_data_hints(hash_large), Some(hints));
        });
    }

    #[test]
    fn entry_data_hints_collision_small_small() {
        for_each_mode(|c| {
            let mut index = index(c);
            let hints1 = MemoryEntryDataHints(1);
            assert!(index.insert(HASH1, RES_ID1));
            index.set_entry_data_hints(HASH1, RES_ID1, hints1);
            assert!(index.insert(HASH1, RES_ID2));
            // Even without hints for the second entry, an ambiguous hash fails.
            assert_eq!(index.get_entry_data_hints(HASH1), None);
            assert!(index.remove(HASH1, RES_ID2));
            assert_eq!(index.get_entry_data_hints(HASH1), Some(hints1));
        });
    }

    #[test]
    fn entry_data_hints_collision_large_large() {
        for_each_mode(|c| {
            let mut index = index(c);
            let hash_large = CacheEntryKeyHash(3);
            let res_id_large1 = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 1);
            let res_id_large2 = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 2);
            let hints = MemoryEntryDataHints(3);
            assert!(index.insert(hash_large, res_id_large1));
            index.set_entry_data_hints(hash_large, res_id_large1, hints);
            assert!(index.insert(hash_large, res_id_large2));
            assert_eq!(index.get_entry_data_hints(hash_large), None);
            assert!(index.remove(hash_large, res_id_large2));
            assert_eq!(index.get_entry_data_hints(hash_large), Some(hints));
        });
    }

    #[test]
    fn entry_data_hints_collision_small_large() {
        for_each_mode(|c| {
            let mut index = index(c);
            let hash_collision = CacheEntryKeyHash(10);
            let res_id_small = SqlPersistentStoreResId(100);
            let res_id_large = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 1);
            let hints = MemoryEntryDataHints(1);
            assert!(index.insert(hash_collision, res_id_small));
            index.set_entry_data_hints(hash_collision, res_id_small, hints);
            assert!(index.insert(hash_collision, res_id_large));
            assert_eq!(index.get_entry_data_hints(hash_collision), None);
            assert!(index.remove(hash_collision, res_id_large));
            assert_eq!(index.get_entry_data_hints(hash_collision), Some(hints));
        });
    }

    #[test]
    fn entry_data_hints_no_hint() {
        for_each_mode(|c| {
            let mut index = index(c);
            assert!(index.insert(HASH1, RES_ID1));
            assert_eq!(index.get_entry_data_hints(HASH1), None);
        });
    }

    #[test]
    fn entry_data_hints_collision_32_unique_64() {
        for_each_mode(|c| {
            let mut index = index(c);
            let res_id32_1 = SqlPersistentStoreResId(100);
            let res_id32_2 = SqlPersistentStoreResId(101);
            let res_id64 = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 1);
            let hints = MemoryEntryDataHints(1);
            assert!(index.insert(HASH1, res_id32_1));
            assert!(index.insert(HASH1, res_id32_2));
            assert!(index.insert(HASH1, res_id64));
            index.set_entry_data_hints(HASH1, res_id64, hints);
            // Nullopt because of the collision in the 32-bit map.
            assert_eq!(index.get_entry_data_hints(HASH1), None);
        });
    }

    #[test]
    fn entry_data_hints_collision_64_unique_32() {
        for_each_mode(|c| {
            let mut index = index(c);
            let res_id32 = SqlPersistentStoreResId(100);
            let res_id64_1 = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 1);
            let res_id64_2 = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 2);
            let hints = MemoryEntryDataHints(1);
            assert!(index.insert(HASH1, res_id32));
            assert!(index.insert(HASH1, res_id64_1));
            assert!(index.insert(HASH1, res_id64_2));
            index.set_entry_data_hints(HASH1, res_id32, hints);
            // Nullopt because of the collision in the 64-bit map.
            assert_eq!(index.get_entry_data_hints(HASH1), None);
        });
    }

    #[test]
    fn get_res_ids_with_hints() {
        for_each_mode(|c| {
            let mut index = index(c);
            let hash_large = CacheEntryKeyHash(3);
            let res_id_large = SqlPersistentStoreResId(RES_ID_LARGE_BASE + 1);
            let hash_both = CacheEntryKeyHash(4);
            let res_id_both = SqlPersistentStoreResId(4);
            assert!(index.insert(HASH1, RES_ID1));
            assert!(index.insert(HASH2, RES_ID2));
            assert!(index.insert(hash_large, res_id_large));
            assert!(index.insert(hash_both, res_id_both));
            let hint1 = MemoryEntryDataHints(1 << 0);
            let hint2 = MemoryEntryDataHints(1 << 1);
            // Set hints.
            index.set_entry_data_hints(HASH1, RES_ID1, hint1);
            index.set_entry_data_hints(HASH2, RES_ID2, hint2);
            index.set_entry_data_hints(hash_large, res_id_large, hint1);
            index.set_entry_data_hints(
                hash_both,
                res_id_both,
                MemoryEntryDataHints(hint1.value() | hint2.value()),
            );
            // Entries with hint1, at least.
            let mut got = index.get_res_ids_with_hints(hint1);
            got.sort_by_key(|r| r.0);
            assert_eq!(got, vec![RES_ID1, res_id_both, res_id_large]);
            // Entries with hint2, at least.
            let mut got = index.get_res_ids_with_hints(hint2);
            got.sort_by_key(|r| r.0);
            assert_eq!(got, vec![RES_ID2, res_id_both]);
            // Entries that have both hints.
            let got =
                index.get_res_ids_with_hints(MemoryEntryDataHints(hint1.value() | hint2.value()));
            assert_eq!(got, vec![res_id_both]);
        });
    }

    #[test]
    fn consolidated_flag() {
        for_each_mode(|c| {
            let index = index(c);
            assert_eq!(index.is_consolidated_in_memory_index_enabled(), c);
        });
    }

    #[test]
    fn get_entry_data_hints_returns_none_on_collision() {
        for_each_mode(|c| {
            let mut index = index(c);
            assert!(index.insert(HASH1, RES_ID1));
            assert!(index.insert(HASH1, RES_ID2));
            // Case 1: no entries for the hash.
            assert_eq!(index.get_entry_data_hints(HASH2), None);
            // Case 2: multiple entries for the hash.
            assert_eq!(index.get_entry_data_hints(HASH1), None);
        });
    }

    #[test]
    fn for_each() {
        for_each_mode(|c| {
            if !c {
                // ForEach is only supported when the consolidated index is on.
                return;
            }
            let mut index = index(c);
            let hints = MemoryEntryDataHints(1);
            assert!(index.insert(HASH1, RES_ID1));
            index.set_entry_data_hints(HASH1, RES_ID1, hints);
            let mut call_count = 0;
            index.for_each(|hash, res_id, in_memory_data| {
                assert_eq!(hash, HASH1);
                assert_eq!(res_id, RES_ID1);
                assert_eq!(in_memory_data, hints);
                call_count += 1;
            });
            assert_eq!(call_count, 1);
            // The second index.
            let hash_large = CacheEntryKeyHash(3);
            let res_id_large = SqlPersistentStoreResId((1i64 << 33) + 1);
            let hints_large = MemoryEntryDataHints(2);
            assert!(index.insert(hash_large, res_id_large));
            index.set_entry_data_hints(hash_large, res_id_large, hints_large);
            call_count = 0;
            index.for_each(|hash, res_id, in_memory_data| {
                assert!(res_id == RES_ID1 || res_id == res_id_large);
                call_count += 1;
                if res_id == RES_ID1 {
                    assert_eq!(in_memory_data, hints);
                } else if res_id == res_id_large {
                    assert_eq!(hash, hash_large);
                    assert_eq!(in_memory_data, hints_large);
                }
            });
            assert_eq!(call_count, 2);
        });
    }

    #[test]
    fn set_entry_last_used_and_usage() {
        for_each_mode(|c| {
            if !c {
                return;
            }
            let mut index = index(c);
            let last_used = time_from_seconds_since_unix_epoch(100.0);
            let bytes_usage = 512u64;
            assert!(index.insert(HASH1, RES_ID1));
            index.set_entry_last_used_and_usage(HASH1, RES_ID1, last_used, Some(bytes_usage));
            let metadata = index.get_entry_metadata_for_testing(HASH1, RES_ID1);
            let Some(metadata) = metadata else {
                panic!("the entry should have metadata");
            };
            assert_eq!(metadata.last_used, last_used);
            assert_eq!(metadata.bytes_usage, bytes_usage);
            // The second index.
            let hash_large = CacheEntryKeyHash(3);
            let res_id_large = SqlPersistentStoreResId((1i64 << 33) + 1);
            assert!(index.insert(hash_large, res_id_large));
            index.set_entry_last_used_and_usage(
                hash_large,
                res_id_large,
                last_used,
                Some(bytes_usage),
            );
            let metadata = index.get_entry_metadata_for_testing(hash_large, res_id_large);
            let Some(metadata) = metadata else {
                panic!("the entry should have metadata");
            };
            assert_eq!(metadata.last_used, last_used);
            assert_eq!(metadata.bytes_usage, bytes_usage);
        });
    }

    #[test]
    fn set_entry_last_used_and_usage_boundary_values() {
        for_each_mode(|c| {
            if !c {
                return;
            }
            let mut index = index(c);
            let last_used = time_from_seconds_since_unix_epoch(100.0);
            assert!(index.insert(HASH1, RES_ID1));
            let mut verify_usage = |bytes_usage: u64, expected_stored_usage: u64| {
                index.set_entry_last_used_and_usage(HASH1, RES_ID1, last_used, Some(bytes_usage));
                let metadata = index.get_entry_metadata_for_testing(HASH1, RES_ID1);
                let Some(metadata) = metadata else {
                    panic!("the entry should have metadata");
                };
                assert_eq!(metadata.bytes_usage, expected_stored_usage);
            };
            verify_usage(0, 0);
            verify_usage(1, 256);
            verify_usage(255, 256);
            verify_usage(256, 256);
            verify_usage(257, 512);
            let max_chunks = (1u64 << 30) - 1;
            let max_bytes = max_chunks << 8;
            verify_usage(max_bytes, max_bytes);
            // Exceeds the maximum, so it is capped.
            verify_usage(max_bytes + 1, max_bytes);
            verify_usage(1u64 << 40, max_bytes);
        });
    }

    #[test]
    fn get_entry_metadata_for_testing_none() {
        for_each_mode(|c| {
            if !c {
                return;
            }
            let mut index = index(c);
            let hash_large = CacheEntryKeyHash(3);
            let res_id_large = SqlPersistentStoreResId((1i64 << 33) + 1);
            assert!(index.insert(HASH1, RES_ID1));
            assert!(index.insert(hash_large, res_id_large));
            // An entry that is not in the index.
            assert_eq!(index.get_entry_metadata_for_testing(HASH2, RES_ID1), None);
            assert_eq!(
                index.get_entry_metadata_for_testing(HASH2, res_id_large),
                None
            );
        });
    }

    #[test]
    fn get_entry_metadata_for_testing_no_impl64() {
        for_each_mode(|c| {
            if !c {
                return;
            }
            let index = index(c);
            let hash_large = CacheEntryKeyHash(3);
            let res_id_large = SqlPersistentStoreResId((1i64 << 33) + 1);
            // Nothing was inserted with a large id, so the second index is not
            // made.
            assert_eq!(
                index.get_entry_metadata_for_testing(hash_large, res_id_large),
                None
            );
        });
    }

    #[test]
    fn for_each_and_metadata() {
        for_each_mode(|c| {
            if !c {
                return;
            }
            let mut index = index(c);
            // `base::Time::Now()` is replaced by a fixed time with a fraction of a
            // second, so the test does not depend on the clock.
            let now = time_from_seconds_since_unix_epoch(1_700_000_000.75);
            let bytes = 1024u64;
            let hints = MemoryEntryDataHints(1);
            assert!(index.insert(HASH1, RES_ID1));
            index.set_entry_last_used_and_usage(HASH1, RES_ID1, now, Some(bytes));
            index.set_entry_data_hints(HASH1, RES_ID1, hints);
            index.set_entry_metadata_ready();
            let mut called = false;
            index.for_each_with_metadata(|hash, res_id, last_used, usage, hints_seen| {
                assert_eq!(hash, HASH1);
                assert_eq!(res_id, RES_ID1);
                // The last used time is stored in seconds.
                assert_eq!(
                    in_seconds_since_unix_epoch(last_used) as u32,
                    in_seconds_since_unix_epoch(now) as u32
                );
                // The usage is stored in 256-byte chunks.
                assert_eq!(usage, bytes);
                assert_eq!(hints_seen, hints);
                called = true;
            });
            assert!(called);
        });
    }
}
