// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/disk_format_base.h`: the on-disk layout
//! of the block files.
//!
//! A block file stores blocks of one size. It has a fixed-size header
//! ([`BlockFileHeader`]) for bookkeeping, and grows as needed. These are plain
//! Rust structs with the same fields. `to_bytes` and `from_bytes` write and
//! read the on-disk layout, little-endian, with the sizes that the C++
//! `static_assert`s check.

use std::cell::Cell;

/// `CacheAddr`: a storage address, see [`crate::blockfile::addr::Addr`].
pub type CacheAddr = u32;

/// `kBlockVersion2`: version 2.0.
pub const BLOCK_VERSION2: u32 = 0x20000;
/// `kBlockMagic`.
pub const BLOCK_MAGIC: u32 = 0xC104_CAC3;
/// `kBlockHeaderSize`: two pages, almost 64k entries.
pub const BLOCK_HEADER_SIZE: i32 = 8192;
/// `kMaxBlocks`.
pub const MAX_BLOCKS: i32 = (BLOCK_HEADER_SIZE - 80) * 8;
/// `kNumExtraBlocks`: how fast files grow.
pub const NUM_EXTRA_BLOCKS: i32 = 1024;

/// `AllocBitmap`: a bitmap of the used blocks of a block file.
pub type AllocBitmap = [u32; (MAX_BLOCKS / 32) as usize];

/// `BlockFileHeader`: the header of a block file. It is `kBlockHeaderSize`
/// bytes long on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockFileHeader {
    pub magic: u32,
    pub version: u32,
    /// Index of this file.
    pub this_file: i16,
    /// Next file when this one is full.
    pub next_file: i16,
    /// Size of the blocks of this file.
    pub entry_size: i32,
    /// Number of stored entries.
    pub num_entries: i32,
    /// Current maximum number of entries.
    pub max_entries: i32,
    /// Counters of empty entries for each type.
    pub empty: [i32; 4],
    /// Last used position for each entry type.
    pub hints: [i32; 4],
    /// Keeps track of updates to the header. Changed by
    /// [`crate::blockfile::file_lock::FileLock`], which borrows this cell.
    pub updating: Cell<i32>,
    pub user: [i32; 5],
    pub allocation_map: AllocBitmap,
}

impl Default for BlockFileHeader {
    fn default() -> Self {
        Self {
            magic: 0,
            version: 0,
            this_file: 0,
            next_file: 0,
            entry_size: 0,
            num_entries: 0,
            max_entries: 0,
            empty: [0; 4],
            hints: [0; 4],
            updating: Cell::new(0),
            user: [0; 5],
            allocation_map: [0; (MAX_BLOCKS / 32) as usize],
        }
    }
}

/// `SparseHeader`: the control information of a parent or child entry. It
/// is stored at offset 0 of data stream 2, and is followed by a bitmap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SparseHeader {
    /// The parent and children signature.
    pub signature: i64,
    /// Structure identifier (equal to `kIndexMagic`).
    pub magic: u32,
    /// Key length for the parent entry.
    pub parent_key_len: i32,
    /// Index of the last written block.
    pub last_block: i32,
    /// Length of the last written block.
    pub last_block_len: i32,
    pub dummy: [i32; 10],
}

/// `SparseData`: the sparse header and its bitmap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SparseData {
    pub header: SparseHeader,
    /// Bitmap of known children (parent entries), or of used blocks (child
    /// entries).
    pub bitmap: [u32; 32],
}

/// `kNumSparseBits`: the number of blocks stored by a child entry.
pub const NUM_SPARSE_BITS: i32 = 1024;

/// `sizeof(SparseHeader)` on disk.
pub const SPARSE_HEADER_DISK_SIZE: usize = 64;
/// `sizeof(SparseData)` on disk: the header and `NUM_SPARSE_BITS / 8` bytes.
pub const SPARSE_DATA_DISK_SIZE: usize = SPARSE_HEADER_DISK_SIZE + 128;
/// `sizeof(BlockFileHeader)` on disk: `BLOCK_HEADER_SIZE` bytes.
pub const BLOCK_FILE_HEADER_DISK_SIZE: usize = BLOCK_HEADER_SIZE as usize;

const _: () = assert!(
    std::mem::size_of::<SparseData>()
        == std::mem::size_of::<SparseHeader>() + (NUM_SPARSE_BITS / 8) as usize
);

/// Little-endian writer for the on-disk structures.
#[derive(Default)]
pub(crate) struct DiskWriter {
    buf: Vec<u8>,
}

impl DiskWriter {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
        }
    }

    pub(crate) fn i16(&mut self, value: i16) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn u32(&mut self, value: u32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn i32(&mut self, value: i32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn u64(&mut self, value: u64) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn i64(&mut self, value: i64) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn bytes(&mut self, value: &[u8]) {
        self.buf.extend_from_slice(value);
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.buf
    }
}

/// Little-endian reader for the on-disk structures. Every read returns `None`
/// when the data ends first, so damaged or short input cannot cause a panic.
pub(crate) struct DiskReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> DiskReader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// The number of bytes that are not read yet.
    pub(crate) fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub(crate) fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(count)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(bytes)
    }

    pub(crate) fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    pub(crate) fn i16(&mut self) -> Option<i16> {
        Some(i16::from_le_bytes(self.array()?))
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.array()?))
    }

    pub(crate) fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.array()?))
    }

    pub(crate) fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.array()?))
    }

    pub(crate) fn i64(&mut self) -> Option<i64> {
        Some(i64::from_le_bytes(self.array()?))
    }
}

impl BlockFileHeader {
    /// Writes the header in its on-disk layout, `BLOCK_FILE_HEADER_DISK_SIZE`
    /// bytes long, little-endian. The `updating` counter is written as is.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = DiskWriter::with_capacity(BLOCK_FILE_HEADER_DISK_SIZE);
        w.u32(self.magic);
        w.u32(self.version);
        w.i16(self.this_file);
        w.i16(self.next_file);
        w.i32(self.entry_size);
        w.i32(self.num_entries);
        w.i32(self.max_entries);
        for value in self.empty {
            w.i32(value);
        }
        for value in self.hints {
            w.i32(value);
        }
        w.i32(self.updating.get());
        for value in self.user {
            w.i32(value);
        }
        for word in self.allocation_map {
            w.u32(word);
        }
        w.finish()
    }

    /// Reads a header from its on-disk layout. Returns `None` when `data` is
    /// shorter than `BLOCK_FILE_HEADER_DISK_SIZE` bytes. Nothing is checked
    /// beyond that: the magic and the version are the caller's to check.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < BLOCK_FILE_HEADER_DISK_SIZE {
            return None;
        }
        let mut r = DiskReader::new(data);
        let magic = r.u32()?;
        let version = r.u32()?;
        let this_file = r.i16()?;
        let next_file = r.i16()?;
        let entry_size = r.i32()?;
        let num_entries = r.i32()?;
        let max_entries = r.i32()?;
        let mut empty = [0; 4];
        for value in &mut empty {
            *value = r.i32()?;
        }
        let mut hints = [0; 4];
        for value in &mut hints {
            *value = r.i32()?;
        }
        let updating = Cell::new(r.i32()?);
        let mut user = [0; 5];
        for value in &mut user {
            *value = r.i32()?;
        }
        let mut allocation_map = [0; (MAX_BLOCKS / 32) as usize];
        for word in &mut allocation_map {
            *word = r.u32()?;
        }
        Some(Self {
            magic,
            version,
            this_file,
            next_file,
            entry_size,
            num_entries,
            max_entries,
            empty,
            hints,
            updating,
            user,
            allocation_map,
        })
    }
}

impl SparseHeader {
    /// Writes the header in its on-disk layout, `SPARSE_HEADER_DISK_SIZE` bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = DiskWriter::with_capacity(SPARSE_HEADER_DISK_SIZE);
        self.write_to(&mut w);
        w.finish()
    }

    /// Reads a header from its on-disk layout.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        Self::read_from(&mut DiskReader::new(data))
    }

    pub(crate) fn write_to(&self, w: &mut DiskWriter) {
        w.i64(self.signature);
        w.u32(self.magic);
        w.i32(self.parent_key_len);
        w.i32(self.last_block);
        w.i32(self.last_block_len);
        for value in self.dummy {
            w.i32(value);
        }
    }

    pub(crate) fn read_from(r: &mut DiskReader<'_>) -> Option<Self> {
        let signature = r.i64()?;
        let magic = r.u32()?;
        let parent_key_len = r.i32()?;
        let last_block = r.i32()?;
        let last_block_len = r.i32()?;
        let mut dummy = [0; 10];
        for value in &mut dummy {
            *value = r.i32()?;
        }
        Some(Self {
            signature,
            magic,
            parent_key_len,
            last_block,
            last_block_len,
            dummy,
        })
    }
}

impl SparseData {
    /// Writes the sparse header and the bitmap, `SPARSE_DATA_DISK_SIZE` bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = DiskWriter::with_capacity(SPARSE_DATA_DISK_SIZE);
        self.header.write_to(&mut w);
        for word in self.bitmap {
            w.u32(word);
        }
        w.finish()
    }

    /// Reads the sparse header and the bitmap. Returns `None` when `data` is
    /// shorter than `SPARSE_DATA_DISK_SIZE` bytes.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < SPARSE_DATA_DISK_SIZE {
            return None;
        }
        let mut r = DiskReader::new(data);
        let header = SparseHeader::read_from(&mut r)?;
        let mut bitmap = [0; 32];
        for word in &mut bitmap {
            *word = r.u32()?;
        }
        Some(Self { header, bitmap })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_sizes() {
        assert_eq!(BlockFileHeader::default().to_bytes().len(), 8192);
        assert_eq!(BLOCK_FILE_HEADER_DISK_SIZE, 8192);
        assert_eq!(SparseHeader::default().to_bytes().len(), 64);
        assert_eq!(SparseData::default().to_bytes().len(), 192);
        assert_eq!(SPARSE_DATA_DISK_SIZE, 192);
    }

    #[test]
    fn block_file_header_offsets_and_round_trip() {
        let mut header = BlockFileHeader {
            magic: BLOCK_MAGIC,
            version: BLOCK_VERSION2,
            this_file: -2,
            next_file: 7,
            entry_size: 36,
            num_entries: 3,
            max_entries: 4,
            empty: [1, 2, 3, 4],
            hints: [5, 6, 7, 8],
            updating: Cell::new(9),
            user: [10, 11, 12, 13, 14],
            allocation_map: [0; (MAX_BLOCKS / 32) as usize],
        };
        header.allocation_map[2027] = 0xDEAD_BEEF;
        let bytes = header.to_bytes();
        // Little-endian magic at offset 0.
        assert_eq!(&bytes[0..4], &[0xC3, 0xCA, 0x04, 0xC1]);
        // `this_file` is a signed 16-bit value at offset 8.
        assert_eq!(&bytes[8..10], &[0xFE, 0xFF]);
        // `updating` starts at offset 56.
        assert_eq!(&bytes[56..60], &9i32.to_le_bytes());
        // The last word of the allocation map ends the header.
        assert_eq!(&bytes[8188..8192], &0xDEAD_BEEFu32.to_le_bytes());
        let decoded = BlockFileHeader::from_bytes(&bytes).expect("decode");
        assert_eq!(decoded, header);
    }

    #[test]
    fn block_file_header_short_input_is_rejected() {
        let bytes = BlockFileHeader::default().to_bytes();
        assert!(BlockFileHeader::from_bytes(&bytes[..8191]).is_none());
        assert!(BlockFileHeader::from_bytes(&[]).is_none());
    }

    #[test]
    fn sparse_data_round_trip() {
        let mut data = SparseData::default();
        data.header.signature = -5;
        data.header.magic = 0xC103_CAC3;
        data.header.parent_key_len = 12;
        data.header.last_block = 3;
        data.header.last_block_len = 99;
        data.header.dummy[9] = 42;
        data.bitmap[31] = 0x8000_0001;
        let bytes = data.to_bytes();
        assert_eq!(bytes.len(), 192);
        assert_eq!(&bytes[0..8], &(-5i64).to_le_bytes());
        assert_eq!(&bytes[188..192], &0x8000_0001u32.to_le_bytes());
        assert_eq!(SparseData::from_bytes(&bytes), Some(data));
        assert!(SparseData::from_bytes(&bytes[..191]).is_none());
        assert_eq!(SparseHeader::from_bytes(&bytes[..64]), Some(data.header));
    }
}
