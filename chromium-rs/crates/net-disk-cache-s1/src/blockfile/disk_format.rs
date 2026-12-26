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

use crate::blockfile::disk_format_base::{CacheAddr, DiskReader, DiskWriter};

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

/// `sizeof(LruData)` on disk.
pub const LRU_DATA_DISK_SIZE: usize = 112;
/// `sizeof(IndexHeader)` on disk (`static_assert` in `disk_format.cc`).
pub const INDEX_HEADER_DISK_SIZE: usize = 368;

impl LruData {
    fn write_to(&self, w: &mut DiskWriter) {
        for value in self.pad1 {
            w.i32(value);
        }
        w.i32(self.filled);
        for value in self.sizes {
            w.i32(value);
        }
        for value in self.heads {
            w.u32(value);
        }
        for value in self.tails {
            w.u32(value);
        }
        w.u32(self.transaction);
        w.i32(self.operation);
        w.i32(self.operation_list);
        for value in self.pad2 {
            w.i32(value);
        }
    }

    fn read_from(r: &mut DiskReader<'_>) -> Option<Self> {
        let mut pad1 = [0; 2];
        for value in &mut pad1 {
            *value = r.i32()?;
        }
        let filled = r.i32()?;
        let mut sizes = [0; 5];
        for value in &mut sizes {
            *value = r.i32()?;
        }
        let mut heads = [0; 5];
        for value in &mut heads {
            *value = r.u32()?;
        }
        let mut tails = [0; 5];
        for value in &mut tails {
            *value = r.u32()?;
        }
        let transaction = r.u32()?;
        let operation = r.i32()?;
        let operation_list = r.i32()?;
        let mut pad2 = [0; 7];
        for value in &mut pad2 {
            *value = r.i32()?;
        }
        Some(Self {
            pad1,
            filled,
            sizes,
            heads,
            tails,
            transaction,
            operation,
            operation_list,
            pad2,
        })
    }
}

impl IndexHeader {
    /// Writes the header in its on-disk layout, `INDEX_HEADER_DISK_SIZE` bytes,
    /// little-endian.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = DiskWriter::with_capacity(INDEX_HEADER_DISK_SIZE);
        self.write_to(&mut w);
        w.finish()
    }

    fn write_to(&self, w: &mut DiskWriter) {
        w.u32(self.magic);
        w.u32(self.version);
        w.i32(self.num_entries);
        w.i32(self.old_v2_num_bytes);
        w.i32(self.last_file);
        w.i32(self.this_id);
        w.u32(self.stats);
        w.i32(self.table_len);
        w.i32(self.crash);
        w.i32(self.experiment);
        w.u64(self.create_time);
        w.i64(self.num_bytes);
        w.i32(self.corruption_detected);
        for value in self.pad {
            w.i32(value);
        }
        self.lru.write_to(w);
    }

    /// Reads a header from its on-disk layout. Returns `None` when `data` is
    /// shorter than `INDEX_HEADER_DISK_SIZE` bytes.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < INDEX_HEADER_DISK_SIZE {
            return None;
        }
        Self::read_from(&mut DiskReader::new(data))
    }

    fn read_from(r: &mut DiskReader<'_>) -> Option<Self> {
        let magic = r.u32()?;
        let version = r.u32()?;
        let num_entries = r.i32()?;
        let old_v2_num_bytes = r.i32()?;
        let last_file = r.i32()?;
        let this_id = r.i32()?;
        let stats = r.u32()?;
        let table_len = r.i32()?;
        let crash = r.i32()?;
        let experiment = r.i32()?;
        let create_time = r.u64()?;
        let num_bytes = r.i64()?;
        let corruption_detected = r.i32()?;
        let mut pad = [0; 49];
        for value in &mut pad {
            *value = r.i32()?;
        }
        let lru = LruData::read_from(r)?;
        Some(Self {
            magic,
            version,
            num_entries,
            old_v2_num_bytes,
            last_file,
            this_id,
            stats,
            table_len,
            crash,
            experiment,
            create_time,
            num_bytes,
            corruption_detected,
            pad,
            lru,
        })
    }
}

impl Index {
    /// Writes the header, then the `table.len()` table entries. The caller
    /// keeps `header.table_len` equal to `table.len()`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = DiskWriter::with_capacity(INDEX_HEADER_DISK_SIZE + 4 * self.table.len());
        self.header.write_to(&mut w);
        for &addr in &self.table {
            w.u32(addr);
        }
        w.finish()
    }

    /// Reads the header and the table. The table size is `header.table_len`, or
    /// `INDEX_TABLESIZE` when that is zero. A negative size is rejected, and so
    /// is a size that the data does not hold, so a damaged header cannot make
    /// the table larger than the file.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        let mut r = DiskReader::new(data);
        let header = IndexHeader::read_from(&mut r)?;
        let size = match header.table_len {
            0 => INDEX_TABLESIZE,
            len => usize::try_from(len).ok()?,
        };
        if size.checked_mul(4)? > r.remaining() {
            return None;
        }
        let mut table = Vec::with_capacity(size);
        for _ in 0..size {
            table.push(r.u32()?);
        }
        Some(Self { header, table })
    }
}

impl EntryStore {
    /// Writes the entry in its on-disk layout, `ENTRY_STORE_SIZE` bytes,
    /// little-endian.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = DiskWriter::with_capacity(ENTRY_STORE_SIZE);
        w.u32(self.hash);
        w.u32(self.next);
        w.u32(self.rankings_node);
        w.i32(self.reuse_count);
        w.i32(self.refetch_count);
        w.i32(self.state);
        w.u64(self.creation_time);
        w.i32(self.key_len);
        w.u32(self.long_key);
        for value in self.data_size {
            w.i32(value);
        }
        for value in self.data_addr {
            w.u32(value);
        }
        w.u32(self.flags);
        for value in self.pad {
            w.i32(value);
        }
        w.u32(self.self_hash);
        w.bytes(&self.key);
        w.finish()
    }

    /// Reads an entry from its on-disk layout. Returns `None` when `data` is
    /// shorter than `ENTRY_STORE_SIZE` bytes.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < ENTRY_STORE_SIZE {
            return None;
        }
        let mut r = DiskReader::new(data);
        let hash = r.u32()?;
        let next = r.u32()?;
        let rankings_node = r.u32()?;
        let reuse_count = r.i32()?;
        let refetch_count = r.i32()?;
        let state = r.i32()?;
        let creation_time = r.u64()?;
        let key_len = r.i32()?;
        let long_key = r.u32()?;
        let mut data_size = [0; 4];
        for value in &mut data_size {
            *value = r.i32()?;
        }
        let mut data_addr = [0; 4];
        for value in &mut data_addr {
            *value = r.u32()?;
        }
        let flags = r.u32()?;
        let mut pad = [0; 4];
        for value in &mut pad {
            *value = r.i32()?;
        }
        let self_hash = r.u32()?;
        let key: [u8; ENTRY_STORE_KEY_LEN] = r.array()?;
        Some(Self {
            hash,
            next,
            rankings_node,
            reuse_count,
            refetch_count,
            state,
            creation_time,
            key_len,
            long_key,
            data_size,
            data_addr,
            flags,
            pad,
            self_hash,
            key,
        })
    }
}

impl RankingsNode {
    /// Writes the node in its on-disk layout, `RANKINGS_NODE_DISK_SIZE` bytes
    /// (the packed C++ struct), little-endian.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = DiskWriter::with_capacity(RANKINGS_NODE_DISK_SIZE);
        w.u64(self.last_used);
        w.u64(self.no_longer_used_last_modified);
        w.u32(self.next);
        w.u32(self.prev);
        w.u32(self.contents);
        w.i32(self.dirty);
        w.u32(self.self_hash);
        w.finish()
    }

    /// Reads a node from its on-disk layout. Returns `None` when `data` is
    /// shorter than `RANKINGS_NODE_DISK_SIZE` bytes.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < RANKINGS_NODE_DISK_SIZE {
            return None;
        }
        let mut r = DiskReader::new(data);
        Some(Self {
            last_used: r.u64()?,
            no_longer_used_last_modified: r.u64()?,
            next: r.u32()?,
            prev: r.u32()?,
            contents: r.u32()?,
            dirty: r.i32()?,
            self_hash: r.u32()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_sizes_match_the_static_asserts() {
        assert_eq!(IndexHeader::default().to_bytes().len(), 368);
        assert_eq!(INDEX_HEADER_DISK_SIZE, 368);
        let mut w = DiskWriter::with_capacity(LRU_DATA_DISK_SIZE);
        LruData::default().write_to(&mut w);
        assert_eq!(w.finish().len(), 112);
        assert_eq!(LRU_DATA_DISK_SIZE, 112);
        assert_eq!(EntryStore::default().to_bytes().len(), 256);
        assert_eq!(ENTRY_STORE_SIZE, 256);
        assert_eq!(RankingsNode::default().to_bytes().len(), 36);
        assert_eq!(RANKINGS_NODE_DISK_SIZE, 36);
        assert_eq!(MAX_INTERNAL_KEY_LENGTH, 927);
    }

    #[test]
    fn index_header_default_has_magic_and_version() {
        let bytes = IndexHeader::default().to_bytes();
        assert_eq!(&bytes[0..4], &INDEX_MAGIC.to_le_bytes());
        assert_eq!(&bytes[4..8], &CURRENT_VERSION.to_le_bytes());
        // The LRU data starts after the 256 bytes of the header fields.
        assert_eq!(bytes.len() - LRU_DATA_DISK_SIZE, 256);
    }

    #[test]
    fn index_header_round_trip() {
        let mut header = IndexHeader {
            num_entries: 5,
            old_v2_num_bytes: -1,
            last_file: 2,
            this_id: 77,
            stats: 0x8000_0042,
            table_len: 0,
            crash: 1,
            experiment: 3,
            create_time: 0x0102_0304_0506_0708,
            num_bytes: -9,
            corruption_detected: 1,
            ..IndexHeader::default()
        };
        header.pad[48] = 4;
        header.lru.filled = 1;
        header.lru.heads = [1, 2, 3, 4, 5];
        header.lru.pad2[6] = -7;
        let bytes = header.to_bytes();
        assert_eq!(&bytes[40..48], &0x0102_0304_0506_0708u64.to_le_bytes());
        assert_eq!(IndexHeader::from_bytes(&bytes), Some(header));
        assert!(IndexHeader::from_bytes(&bytes[..367]).is_none());
    }

    #[test]
    fn entry_store_layout_and_round_trip() {
        let mut entry = EntryStore {
            hash: 0xAABB_CCDD,
            next: 1,
            rankings_node: 2,
            reuse_count: 3,
            refetch_count: 4,
            state: ENTRY_DOOMED,
            creation_time: 5,
            key_len: 6,
            long_key: 7,
            data_size: [8, 9, 10, 11],
            data_addr: [12, 13, 14, 15],
            flags: CHILD_ENTRY,
            pad: [0; 4],
            self_hash: 16,
            key: [0; ENTRY_STORE_KEY_LEN],
        };
        entry.key[0] = b'a';
        entry.key[159] = b'z';
        let bytes = entry.to_bytes();
        // The key starts at offset 96 and is 160 bytes long.
        assert_eq!(bytes[ENTRY_STORE_KEY_OFFSET], b'a');
        assert_eq!(bytes[ENTRY_STORE_KEY_OFFSET + 159], b'z');
        assert_eq!(bytes[0..4], [0xDD, 0xCC, 0xBB, 0xAA]);
        assert_eq!(EntryStore::from_bytes(&bytes), Some(entry));
        assert!(EntryStore::from_bytes(&bytes[..255]).is_none());
    }

    #[test]
    fn rankings_node_is_36_bytes_packed() {
        let node = RankingsNode {
            last_used: 1,
            no_longer_used_last_modified: 2,
            next: 3,
            prev: 4,
            contents: 5,
            dirty: -1,
            self_hash: 6,
        };
        let bytes = node.to_bytes();
        assert_eq!(bytes.len(), 36);
        // `contents` is at offset 24, `dirty` at 28 and `self_hash` at 32.
        assert_eq!(&bytes[24..28], &5u32.to_le_bytes());
        assert_eq!(&bytes[28..32], &(-1i32).to_le_bytes());
        assert_eq!(&bytes[32..36], &6u32.to_le_bytes());
        assert_eq!(RankingsNode::from_bytes(&bytes), Some(node));
        assert!(RankingsNode::from_bytes(&bytes[..35]).is_none());
    }

    #[test]
    fn index_round_trip_and_damaged_table_length() {
        let mut index = Index::default();
        index.header.table_len = 4;
        index.table = vec![1, 2, 3, 4];
        let bytes = index.to_bytes();
        assert_eq!(bytes.len(), 368 + 16);
        assert_eq!(Index::from_bytes(&bytes), Some(index));

        // A table length that the data does not hold is rejected, without
        // allocating the table.
        let huge = IndexHeader {
            table_len: i32::MAX,
            ..IndexHeader::default()
        };
        assert!(Index::from_bytes(&huge.to_bytes()).is_none());
        let negative = IndexHeader {
            table_len: -1,
            ..IndexHeader::default()
        };
        assert!(Index::from_bytes(&negative.to_bytes()).is_none());
    }
}
