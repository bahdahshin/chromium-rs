// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/addr.{h,cc}`: the storage address of a
//! cache record.
//!
//! ```text
//! 1000 0000 ... : initialized bit
//! 0111 0000 ... : file type
//! separate file: 0000 1111 ... : file number (2^28)
//! block file:    0000 1100 ... reserved, 0000 0011 ... number of blocks (1-4),
//!                0000 0000 1111 1111 0000 0000 0000 0000 file selector,
//!                0000 0000 0000 0000 1111 1111 1111 1111 block number
//! ```

use crate::blockfile::disk_format_base::CacheAddr;

/// `FileType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    /// Separate file on disk.
    External = 0,
    /// Rankings block file.
    Rankings = 1,
    /// 256 byte block file.
    Block256 = 2,
    /// 1k byte block file.
    Block1K = 3,
    /// 4k byte block file.
    Block4K = 4,
    /// External files block file.
    BlockFiles = 5,
    /// Active entries block file.
    BlockEntries = 6,
    /// Evicted entries block file.
    BlockEvicted = 7,
}

impl FileType {
    /// Converts a value of the three type bits. All eight values are valid.
    fn from_bits(bits: u32) -> FileType {
        match bits & 7 {
            0 => FileType::External,
            1 => FileType::Rankings,
            2 => FileType::Block256,
            3 => FileType::Block1K,
            4 => FileType::Block4K,
            5 => FileType::BlockFiles,
            6 => FileType::BlockEntries,
            _ => FileType::BlockEvicted,
        }
    }
}

/// `kMaxBlockSize`.
pub const MAX_BLOCK_SIZE: i32 = 4096 * 4;
/// `kMaxBlockFile`.
pub const MAX_BLOCK_FILE: i16 = 255;
/// `kMaxNumBlocks`.
pub const MAX_NUM_BLOCKS: i32 = 4;
/// `kFirstAdditionalBlockFile`.
pub const FIRST_ADDITIONAL_BLOCK_FILE: i16 = 4;

const INITIALIZED_MASK: u32 = 0x8000_0000;
const FILE_TYPE_MASK: u32 = 0x7000_0000;
const FILE_TYPE_OFFSET: u32 = 28;
const RESERVED_BITS_MASK: u32 = 0x0c00_0000;
const NUM_BLOCKS_MASK: u32 = 0x0300_0000;
const NUM_BLOCKS_OFFSET: u32 = 24;
const FILE_SELECTOR_MASK: u32 = 0x00ff_0000;
const FILE_SELECTOR_OFFSET: u32 = 16;
const START_BLOCK_MASK: u32 = 0x0000_ffff;
const FILE_NAME_MASK: u32 = 0x0fff_ffff;

/// `Addr`: a storage address for a cache record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Addr {
    value: CacheAddr,
}

impl Addr {
    /// `Addr()`: an uninitialized address with value 0.
    pub const fn new() -> Self {
        Self { value: 0 }
    }

    /// `explicit Addr(CacheAddr)`.
    pub const fn from_cache_addr(address: CacheAddr) -> Self {
        Self { value: address }
    }

    /// `Addr(file_type, max_blocks, block_file, index)`.
    pub fn from_parts(file_type: FileType, max_blocks: i32, block_file: i32, index: i32) -> Self {
        let value = (((file_type as u32) << FILE_TYPE_OFFSET) & FILE_TYPE_MASK)
            | ((max_blocks.wrapping_sub(1) as u32).wrapping_shl(NUM_BLOCKS_OFFSET)
                & NUM_BLOCKS_MASK)
            | (((block_file as u32).wrapping_shl(FILE_SELECTOR_OFFSET)) & FILE_SELECTOR_MASK)
            | ((index as u32) & START_BLOCK_MASK)
            | INITIALIZED_MASK;
        Self { value }
    }

    /// `value()`.
    pub const fn value(&self) -> CacheAddr {
        self.value
    }

    /// `set_value`.
    pub fn set_value(&mut self, address: CacheAddr) {
        self.value = address;
    }

    /// `is_initialized()`.
    pub const fn is_initialized(&self) -> bool {
        (self.value & INITIALIZED_MASK) != 0
    }

    /// `is_separate_file()`.
    pub const fn is_separate_file(&self) -> bool {
        (self.value & FILE_TYPE_MASK) == 0
    }

    /// `is_block_file()`.
    pub const fn is_block_file(&self) -> bool {
        !self.is_separate_file()
    }

    /// `file_type()`.
    pub fn file_type(&self) -> FileType {
        FileType::from_bits((self.value & FILE_TYPE_MASK) >> FILE_TYPE_OFFSET)
    }

    /// `FileNumber()`: the file number of a separate file, or the file
    /// selector of a block file.
    pub fn file_number(&self) -> i32 {
        if self.is_separate_file() {
            (self.value & FILE_NAME_MASK) as i32
        } else {
            ((self.value & FILE_SELECTOR_MASK) >> FILE_SELECTOR_OFFSET) as i32
        }
    }

    /// `start_block()`. Only meaningful for block files (`DCHECK`).
    pub fn start_block(&self) -> i32 {
        debug_assert!(self.is_block_file());
        (self.value & START_BLOCK_MASK) as i32
    }

    /// `num_blocks()`. Only meaningful for block files or a zero address
    /// (`DCHECK`).
    pub fn num_blocks(&self) -> i32 {
        debug_assert!(self.is_block_file() || self.value == 0);
        (((self.value & NUM_BLOCKS_MASK) >> NUM_BLOCKS_OFFSET) + 1) as i32
    }

    /// `SetFileNumber`. Returns false if `file_number` does not fit in the
    /// file name bits. Only for separate files (`DCHECK`).
    pub fn set_file_number(&mut self, file_number: i32) -> bool {
        debug_assert!(self.is_separate_file());
        let number = file_number as u32;
        if number & !FILE_NAME_MASK != 0 {
            return false;
        }
        self.value = INITIALIZED_MASK | number;
        true
    }

    /// `BlockSize()`.
    pub fn block_size(&self) -> i32 {
        Self::block_size_for_file_type(self.file_type())
    }

    /// `BlockSizeForFileType`. The external type has no block size, and
    /// returns 0.
    pub fn block_size_for_file_type(file_type: FileType) -> i32 {
        match file_type {
            FileType::Rankings => 36,
            FileType::Block256 => 256,
            FileType::Block1K => 1024,
            FileType::Block4K => 4096,
            FileType::BlockFiles => 8,
            FileType::BlockEntries => 104,
            FileType::BlockEvicted => 48,
            FileType::External => {
                // NOTREACHED() in C++.
                debug_assert!(false, "external files have no block size");
                0
            }
        }
    }

    /// `RequiredFileType(size)`.
    pub fn required_file_type(size: i32) -> FileType {
        if size < 1024 {
            FileType::Block256
        } else if size < 4096 {
            FileType::Block1K
        } else if size <= 4096 * 4 {
            FileType::Block4K
        } else {
            FileType::External
        }
    }

    /// `RequiredBlocks(size, file_type)`: the number of blocks of `file_type`
    /// that `size` bytes need, rounded up.
    pub fn required_blocks(size: i32, file_type: FileType) -> i32 {
        let block_size = i64::from(Self::block_size_for_file_type(file_type));
        // The C++ sum is an int and may overflow; the division below is done in
        // 64 bits, so the result stays exact for every int size.
        ((i64::from(size) + block_size - 1) / block_size) as i32
    }

    /// The reserved bits, which are zero in a valid block address.
    fn reserved_bits(&self) -> u32 {
        self.value & RESERVED_BITS_MASK
    }

    /// `SanityCheck()`: true if this address looks like a valid one.
    pub fn sanity_check(&self) -> bool {
        if !self.is_initialized() {
            return self.value == 0;
        }
        if self.file_type() as u32 > FileType::Block4K as u32 {
            return false;
        }
        if self.is_separate_file() {
            return true;
        }
        self.reserved_bits() == 0
    }

    /// `SanityCheckForEntry()`.
    pub fn sanity_check_for_entry(&self) -> bool {
        if !self.sanity_check() || !self.is_initialized() {
            return false;
        }
        if self.is_separate_file() || self.file_type() != FileType::Block256 {
            return false;
        }
        true
    }

    /// `SanityCheckForRankings()`.
    pub fn sanity_check_for_rankings(&self) -> bool {
        if !self.sanity_check() || !self.is_initialized() {
            return false;
        }
        if self.is_separate_file()
            || self.file_type() != FileType::Rankings
            || self.num_blocks() != 1
        {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_addr_size() {
        let addr1 = Addr::from_cache_addr(0);
        assert!(!addr1.is_initialized());
        // The object is not more expensive than the actual address.
        assert_eq!(std::mem::size_of::<u32>(), std::mem::size_of_val(&addr1));
    }

    #[test]
    fn cache_addr_valid_values() {
        let addr2 = Addr::from_parts(FileType::Block1K, 3, 5, 25);
        assert_eq!(FileType::Block1K, addr2.file_type());
        assert_eq!(3, addr2.num_blocks());
        assert_eq!(5, addr2.file_number());
        assert_eq!(25, addr2.start_block());
        assert_eq!(1024, addr2.block_size());
    }

    #[test]
    fn cache_addr_invalid_values() {
        let addr3 = Addr::from_parts(FileType::Block4K, 0x44, 0x41508, 0x952536);
        assert_eq!(FileType::Block4K, addr3.file_type());
        assert_eq!(4, addr3.num_blocks());
        assert_eq!(8, addr3.file_number());
        assert_eq!(0x2536, addr3.start_block());
        assert_eq!(4096, addr3.block_size());
    }

    #[test]
    fn cache_addr_sanity_check() {
        // First a few valid values.
        assert!(Addr::from_cache_addr(0).sanity_check());
        assert!(Addr::from_cache_addr(0x80001000).sanity_check());
        assert!(Addr::from_cache_addr(0xC3FF_FFFF).sanity_check());
        assert!(Addr::from_cache_addr(0xC0FF_FFFF).sanity_check());
        // Not initialized.
        assert!(!Addr::from_cache_addr(0x20).sanity_check());
        assert!(!Addr::from_cache_addr(0x1000_1000).sanity_check());
        // Invalid file type.
        assert!(!Addr::from_cache_addr(0xD000_1000).sanity_check());
        assert!(!Addr::from_cache_addr(0xF000_0000).sanity_check());
        // Reserved bits.
        assert!(!Addr::from_cache_addr(0x1400_0000).sanity_check());
        assert!(!Addr::from_cache_addr(0x1800_0000).sanity_check());
    }
}
