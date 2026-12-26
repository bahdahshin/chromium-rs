// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/disk_format.{h,cc}`: the layout of the
//! index file and of the entries and rankings nodes.
//!
//! The cache is stored as block files, an index file, and external files.
//! Each entry has a dirty identifier (`this_id` in the index header). An entry
//! whose identifier is not the current one was not closed properly, and is
//! discarded.

use crate::blockfile::disk_format_base::CacheAddr;

/// `kIndexTablesize`: the default size of the index table.
pub const INDEX_TABLESIZE: usize = 0x10000;
/// `kIndexMagic`.
pub const INDEX_MAGIC: u32 = 0xC103_CAC3;
/// `kVersion2_0`.
pub const VERSION2_0: u32 = 0x20000;
/// `kVersion2_1`.
pub const VERSION2_1: u32 = 0x20001;
/// `kVersion3_0`.
pub const VERSION3_0: u32 = 0x30000;
/// `kCurrentVersion`.
pub const CURRENT_VERSION: u32 = VERSION3_0;

/// `LruData`: eviction control data, part of [`IndexHeader`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LruData {
    pub pad1: [i32; 2],
    /// Flag to tell when the cache was filled.
    pub filled: i32,
    pub sizes: [i32; 5],
    pub heads: [CacheAddr; 5],
    pub tails: [CacheAddr; 5],
    /// In-flight operation target.
    pub transaction: CacheAddr,
    /// Actual in-flight operation.
    pub operation: i32,
    /// In-flight operation list.
    pub operation_list: i32,
    pub pad2: [i32; 7],
}

/// `IndexHeader`: the header of the master index file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexHeader {
    pub magic: u32,
    pub version: u32,
    /// Number of entries currently stored.
    pub num_entries: i32,
    /// Total size of the stored data, in versions 2.x.
    pub old_v2_num_bytes: i32,
    /// Last external file created.
    pub last_file: i32,
    /// Id for all entries being changed (dirty flag).
    pub this_id: i32,
    /// Storage for usage data.
    pub stats: CacheAddr,
    /// Actual size of the table (0 == `INDEX_TABLESIZE`).
    pub table_len: i32,
    /// Signals a previous crash.
    pub crash: i32,
    /// Id of an ongoing test.
    pub experiment: i32,
    /// Creation time for this set of files.
    pub create_time: u64,
    /// Total size of the stored data, in version 3.0.
    pub num_bytes: i64,
    /// Set if a problem is detected; discards the cache on the next open.
    pub corruption_detected: i32,
    pub pad: [i32; 49],
    /// Eviction control data.
    pub lru: LruData,
}

impl Default for IndexHeader {
    /// `IndexHeader()`: all zero, except the magic and the version.
    fn default() -> Self {
        Self {
            magic: INDEX_MAGIC,
            version: CURRENT_VERSION,
            num_entries: 0,
            old_v2_num_bytes: 0,
            last_file: 0,
            this_id: 0,
            stats: 0,
            table_len: 0,
            crash: 0,
            experiment: 0,
            create_time: 0,
            num_bytes: 0,
            corruption_detected: 0,
            pad: [0; 49],
            lru: LruData::default(),
        }
    }
}

/// `Index`: the whole index file. The table has `INDEX_TABLESIZE` entries by
/// default. The actual size is `header.table_len`, which may be bigger or
/// smaller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    pub header: IndexHeader,
    pub table: Vec<CacheAddr>,
}

impl Default for Index {
    fn default() -> Self {
        Self {
            header: IndexHeader::default(),
            table: vec![0; INDEX_TABLESIZE],
        }
    }
}

/// `kMaxInternalKeyLength`: the length of the key that fits in the four
/// blocks of an entry, less the terminating NUL.
pub const MAX_INTERNAL_KEY_LENGTH: usize = 4 * ENTRY_STORE_SIZE - ENTRY_STORE_KEY_OFFSET - 1;

/// `sizeof(EntryStore)`.
pub const ENTRY_STORE_SIZE: usize = 256;
/// `offsetof(EntryStore, key)`.
pub const ENTRY_STORE_KEY_OFFSET: usize = 96;
/// The length of the `key` array of [`EntryStore`]: `256 - 24 * 4`.
pub const ENTRY_STORE_KEY_LEN: usize = 256 - 24 * 4;

/// `EntryStore`: the main structure for an entry on the backing storage.
///
/// If the key is longer than the `key` array, it is extended on consecutive
/// blocks (256 bytes each), up to four blocks. After that point, the whole key
/// is stored as a data block or external file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryStore {
    /// Full hash of the key.
    pub hash: u32,
    /// Next entry with the same hash or bucket.
    pub next: CacheAddr,
    /// Rankings node for this entry.
    pub rankings_node: CacheAddr,
    /// How often this entry is used.
    pub reuse_count: i32,
    /// How often this is fetched from the network.
    pub refetch_count: i32,
    /// Current state, one of the `ENTRY_*` constants.
    pub state: i32,
    pub creation_time: u64,
    pub key_len: i32,
    /// Optional address of a long key.
    pub long_key: CacheAddr,
    /// Up to four data streams for each entry.
    pub data_size: [i32; 4],
    pub data_addr: [CacheAddr; 4],
    /// Any combination of the `*_ENTRY` flags.
    pub flags: u32,
    pub pad: [i32; 4],
    /// The hash of the `EntryStore` up to this point.
    pub self_hash: u32,
    /// NUL-terminated key.
    pub key: [u8; ENTRY_STORE_KEY_LEN],
}

impl Default for EntryStore {
    fn default() -> Self {
        Self {
            hash: 0,
            next: 0,
            rankings_node: 0,
            reuse_count: 0,
            refetch_count: 0,
            state: 0,
            creation_time: 0,
            key_len: 0,
            long_key: 0,
            data_size: [0; 4],
            data_addr: [0; 4],
            flags: 0,
            pad: [0; 4],
            self_hash: 0,
            key: [0; ENTRY_STORE_KEY_LEN],
        }
    }
}

/// `EntryState::ENTRY_NORMAL`.
pub const ENTRY_NORMAL: i32 = 0;
/// `EntryState::ENTRY_EVICTED`: the entry was recently evicted from the cache.
pub const ENTRY_EVICTED: i32 = 1;
/// `EntryState::ENTRY_DOOMED`: the entry was doomed.
pub const ENTRY_DOOMED: i32 = 2;

/// `EntryFlags::PARENT_ENTRY`: this entry has child (sparse) entries.
pub const PARENT_ENTRY: u32 = 1;
/// `EntryFlags::CHILD_ENTRY`: a child entry that stores sparse data.
pub const CHILD_ENTRY: u32 = 1 << 1;

/// `RankingsNode`: rankings information for a given entry. The C++ struct is
/// packed to 36 bytes; see [`RANKINGS_NODE_DISK_SIZE`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RankingsNode {
    /// LRU info.
    pub last_used: u64,
    pub no_longer_used_last_modified: u64,
    /// LRU list.
    pub next: CacheAddr,
    /// LRU list.
    pub prev: CacheAddr,
    /// Address of the `EntryStore`.
    pub contents: CacheAddr,
    /// The entry is being modified.
    pub dirty: i32,
    /// The hash of this `RankingsNode`.
    pub self_hash: u32,
}

/// `sizeof(RankingsNode)` on disk. The Rust struct is 40 bytes in memory, since
/// its `u64` fields are 8-byte aligned; the on-disk record is 36 bytes.
pub const RANKINGS_NODE_DISK_SIZE: usize = 36;
