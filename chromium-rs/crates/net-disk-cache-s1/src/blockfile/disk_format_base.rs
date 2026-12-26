// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/disk_format_base.h`: the on-disk layout
//! of the block files.
//!
//! A block file stores blocks of one size. It has a fixed-size header
//! ([`BlockFileHeader`]) for bookkeeping, and grows as needed. These are plain
//! Rust structs with the same fields. Their byte layout, the sizes that the C++
//! `static_assert`s check and the byte order of the file are not ported: nothing
//! in this crate reads or writes the bytes of a file.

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

const _: () = assert!(
    std::mem::size_of::<SparseData>()
        == std::mem::size_of::<SparseHeader>() + (NUM_SPARSE_BITS / 8) as usize
);
