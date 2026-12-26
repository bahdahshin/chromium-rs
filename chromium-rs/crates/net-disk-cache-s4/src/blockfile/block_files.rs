// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/block_files.{h,cc}`: the block files of
//! the blockfile cache, and the allocation map that each of them keeps in its
//! header.
//!
//! The C++ `BlockHeader` is a view of the header that is mapped in memory.
//! Here [`BlockHeader`] owns a copy of the header. It is read from the mapped
//! buffer with [`BlockHeader::from_file`] and written back with
//! [`BlockHeader::store_to`]. Each change that C++ makes through the view is
//! made on the copy, and then stored and flushed, as the `ScopedFlush` of C++
//! does at the end of its scope.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use net_disk_cache_s1::blockfile::addr::{
    Addr, FileType, FIRST_ADDITIONAL_BLOCK_FILE, MAX_BLOCK_FILE, MAX_NUM_BLOCKS,
};
use net_disk_cache_s1::blockfile::disk_format_base::{
    BlockFileHeader, BLOCK_FILE_HEADER_DISK_SIZE, BLOCK_HEADER_SIZE, BLOCK_MAGIC, BLOCK_VERSION2,
    MAX_BLOCKS,
};
use net_disk_cache_s1::blockfile::file::{File, FLAG_WRITE};
use net_disk_cache_s1::blockfile::file_lock::FileLock;
use net_disk_cache_s1::blockfile::mapped_file::MappedFile;
use net_http_s4::disk_cache::FileSystem;

/// `kBlockName`: the prefix of the name of each block file.
const BLOCK_NAME: &str = "data_";

/// `kMinHeaderBlockSize`: the smallest entry size that a header can have.
const MIN_HEADER_BLOCK_SIZE: i32 = 36;

/// `kMaxHeaderBlockSize`: the largest entry size that a header can have.
const MAX_HEADER_BLOCK_SIZE: i32 = 4096;

/// `base::File::FLAG_CREATE`: the file must not exist.
const FLAG_CREATE: u32 = 1 << 1;

/// The block types of the files 0 to 3, in order. The file of index `i`
/// stores the blocks of `BLOCK_FILE_TYPES[i]`, which C++ writes as
/// `FileType(i + 1)`.
const BLOCK_FILE_TYPES: [FileType; 4] = [
    FileType::Rankings,
    FileType::Block256,
    FileType::Block1K,
    FileType::Block4K,
];

/// `s_types`: for each nibble of the bitmap, the number of consecutive blocks
/// that can be stored in it.
const S_TYPES: [u8; 16] = [4, 3, 2, 2, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0];

/// `typedef std::vector<BlockHeader> BlockFilesBitmaps`.
pub type BlockFilesBitmaps = Vec<BlockHeader>;

/// `GetMapBlockType(value)`: the type of block that fits in the nibble.
fn get_map_block_type(value: u32) -> i32 {
    i32::from(S_TYPES[(value & 0xf) as usize])
}

/// Reads the byte `byte_index` of the allocation map. The bytes are the
/// little-endian bytes of its words, which is the on-disk layout.
fn read_map_byte(map: &[u32], byte_index: i32) -> Option<u8> {
    let byte_index = usize::try_from(byte_index).ok()?;
    let word = *map.get(byte_index / 4)?;
    Some((word >> ((byte_index % 4) * 8)) as u8)
}

/// Writes the byte `byte_index` of the allocation map. Returns false if the
/// index is out of range.
fn write_map_byte(map: &mut [u32], byte_index: i32, value: u8) -> bool {
    let Ok(byte_index) = usize::try_from(byte_index) else {
        return false;
    };
    let Some(word) = map.get_mut(byte_index / 4) else {
        return false;
    };
    let shift = (byte_index % 4) * 8;
    *word = (*word & !(0xffu32 << shift)) | (u32::from(value) << shift);
    true
}

/// `BlockHeader`: the header of a block file, in memory. It does no file
/// operation: it only deals with the allocation map and the counters. The
/// header of a block file is all that is needed to allocate and release
/// storage. Access to the storage itself goes through [`BlockFiles`].
#[derive(Clone, Debug)]
pub struct BlockHeader {
    /// The header that this object stands for. It is a copy of the header of
    /// the file, which is written back with [`BlockHeader::store_to`].
    header: BlockFileHeader,
}

impl BlockHeader {
    /// `BlockHeader(BlockFileHeader* header)`. The header is copied.
    pub fn from_header(header: BlockFileHeader) -> Self {
        Self { header }
    }

    /// `BlockHeader(MappedFile* file)`: reads the header from the mapped buffer
    /// of `file`. Returns `None` if nothing is mapped.
    pub fn from_file(file: &MappedFile) -> Option<Self> {
        let bytes = file.buffer()?;
        BlockFileHeader::from_bytes(bytes).map(Self::from_header)
    }

    /// Writes the header to the mapped buffer of `file`. This is where the
    /// changes of C++ become visible to the other views of the file. It does
    /// not flush; see [`commit_header`]. Returns false if the buffer is too
    /// small.
    pub fn store_to(&self, file: &mut MappedFile) -> bool {
        let bytes = self.header.to_bytes();
        match file.as_span().get_mut(..bytes.len()) {
            Some(span) => {
                span.copy_from_slice(&bytes);
                true
            }
            None => false,
        }
    }

    /// `Header()`: the header that this object stands for.
    pub fn header(&self) -> &BlockFileHeader {
        &self.header
    }

    /// `Header()`, for changes.
    pub fn header_mut(&mut self) -> &mut BlockFileHeader {
        &mut self.header
    }

    /// `CreateMapBlock(size, index)`: allocates `size` consecutive blocks, and
    /// returns the index of the first one. Returns `None` if there is no room,
    /// or if `size` is not between 1 and 4. The C++ `index` out-parameter is the
    /// result.
    pub fn create_map_block(&mut self, size: i32) -> Option<i32> {
        if !(1..=MAX_NUM_BLOCKS).contains(&size) {
            return None;
        }
        let target = (size..=MAX_NUM_BLOCKS).find(|&i| self.header.empty[(i - 1) as usize] != 0)?;

        // We are going to process the map on 32-block chunks (32 bits), and on
        // every chunk, iterate through the 8 nibbles where the new block can be
        // located.
        let chunks = self.header.max_entries / 32;
        let mut current = self.header.hints[(target - 1) as usize];
        for _ in 0..chunks {
            if current < 0 || current >= chunks {
                current = 0;
            }
            let Some(&chunk) = self.header.allocation_map.get(current as usize) else {
                break;
            };
            for j in 0..8 {
                if get_map_block_type(chunk >> (4 * j)) != target {
                    continue;
                }
                let _lock = FileLock::new(&self.header.updating);
                let index_offset = j * 4 + 4 - target;
                let index = current * 32 + index_offset;
                let to_add = ((1u32 << size) - 1) << index_offset;
                self.header.num_entries = self.header.num_entries.wrapping_add(1);
                if let Some(word) = self.header.allocation_map.get_mut(current as usize) {
                    *word |= to_add;
                }
                self.header.hints[(target - 1) as usize] = current;
                let empty = &mut self.header.empty[(target - 1) as usize];
                *empty = empty.wrapping_sub(1);
                if target != size {
                    let split = &mut self.header.empty[(target - size - 1) as usize];
                    *split = split.wrapping_add(1);
                }
                return Some(index);
            }
            current += 1;
        }

        // It is possible to have an undetected corruption (for example when the
        // OS crashes), fix it here.
        self.fix_allocation_counters();
        None
    }

    /// `DeleteMapBlock(index, size)`: frees the `size` blocks that start at
    /// `index`. Nothing happens if the arguments are out of range.
    pub fn delete_map_block(&mut self, index: i32, size: i32) {
        if index < 0 || !(0..=MAX_NUM_BLOCKS).contains(&size) {
            return;
        }
        let byte_index = index / 8;
        let Some(byte) = read_map_byte(&self.header.allocation_map, byte_index) else {
            return;
        };
        let mut map_block = byte;
        if index % 8 >= 4 {
            map_block >>= 4;
        }

        // See what type of block will be available after we delete this one.
        let bits_at_end = 4 - size - index % 4;
        let end_mask = ((0xf_i32 << (4 - bits_at_end)) & 0xf) as u8;
        let update_counters = (map_block & end_mask) == 0;
        let new_value = u32::from(map_block) & !(((1u32 << size) - 1) << (index % 4));
        let new_type = get_map_block_type(new_value);

        let _lock = FileLock::new(&self.header.updating);
        let to_clear = (((1u32 << size) - 1) << (index % 8)) as u8;
        let Some(current) = read_map_byte(&self.header.allocation_map, byte_index) else {
            return;
        };
        write_map_byte(
            &mut self.header.allocation_map,
            byte_index,
            current & !to_clear,
        );

        if update_counters {
            if bits_at_end > 0 {
                let empty = &mut self.header.empty[(bits_at_end - 1) as usize];
                *empty = empty.wrapping_sub(1);
            }
            // A type of 0 means that no block is free there, and it has no
            // counter, so there is nothing to count.
            if new_type > 0 {
                let empty = &mut self.header.empty[(new_type - 1) as usize];
                *empty = empty.wrapping_add(1);
            }
        }
        self.header.num_entries = self.header.num_entries.wrapping_sub(1);
    }

    /// `UsedMapBlock(index, size)`: true if the `size` blocks that start at
    /// `index` are all in use. This is a simplified version of
    /// [`BlockHeader::delete_map_block`].
    pub fn used_map_block(&self, index: i32, size: i32) -> bool {
        if index < 0 || !(0..=MAX_NUM_BLOCKS).contains(&size) {
            return false;
        }
        let to_clear = (((1u32 << size) - 1) << (index % 8)) as u8;
        read_map_byte(&self.header.allocation_map, index / 8)
            .is_some_and(|byte| byte & to_clear == to_clear)
    }

    /// `FixAllocationCounters()`: restores the "empty counters" and the
    /// allocation hints from the allocation map.
    pub fn fix_allocation_counters(&mut self) {
        self.header.hints = [0; MAX_NUM_BLOCKS as usize];
        self.header.empty = [0; MAX_NUM_BLOCKS as usize];

        let chunks = usize::try_from(self.header.max_entries / 32).unwrap_or(0);
        for &chunk in self.header.allocation_map.iter().take(chunks) {
            for j in 0..8 {
                let block_type = get_map_block_type(chunk >> (4 * j));
                if block_type != 0 {
                    self.header.empty[(block_type - 1) as usize] += 1;
                }
            }
        }
    }

    /// `NeedToGrowBlockFile(block_count)`: true if this block file should not
    /// be used as-is to store more records.
    pub fn need_to_grow_block_file(&self, block_count: i32) -> bool {
        let mut have_space = false;
        let mut empty_blocks: i32 = 0;
        for (i, &empty) in self.header.empty.iter().enumerate() {
            let i = i as i32;
            empty_blocks = empty_blocks.wrapping_add(empty.wrapping_mul(i + 1));
            if i >= block_count - 1 && empty != 0 {
                have_space = true;
            }
        }

        if self.header.next_file != 0 && empty_blocks < MAX_BLOCKS / 10 {
            // This file is almost full but we already created another one, don't
            // use this file yet so that it is easier to find empty blocks when we
            // start using this file again.
            return true;
        }
        !have_space
    }

    /// `CanAllocate(block_count)`: true if this block file can store an extra
    /// record of `block_count` blocks.
    pub fn can_allocate(&self, block_count: i32) -> bool {
        let start = usize::try_from(block_count - 1).unwrap_or(0);
        self.header
            .empty
            .iter()
            .skip(start)
            .any(|&empty| empty != 0)
    }

    /// `EmptyBlocks()`: the number of empty blocks in this file. It is 0 if a
    /// counter is negative.
    pub fn empty_blocks(&self) -> i32 {
        let mut empty_blocks: i32 = 0;
        for (i, &empty) in self.header.empty.iter().enumerate() {
            empty_blocks = empty_blocks.wrapping_add(empty.wrapping_mul(i as i32 + 1));
            if empty < 0 {
                return 0;
            }
        }
        empty_blocks
    }

    /// `MinimumAllocations()`: the number of allocations of the largest type
    /// that can be satisfied.
    pub fn minimum_allocations(&self) -> i32 {
        self.header.empty[(MAX_NUM_BLOCKS - 1) as usize]
    }

    /// `Capacity()`: the number of blocks that this file can store.
    pub fn capacity(&self) -> i32 {
        self.header.max_entries
    }

    /// `ValidateCounters()`: true if the counters look OK.
    pub fn validate_counters(&self) -> bool {
        if self.header.max_entries < 0
            || self.header.max_entries > MAX_BLOCKS
            || self.header.num_entries < 0
        {
            return false;
        }
        let empty_blocks = i64::from(self.empty_blocks());
        empty_blocks + i64::from(self.header.num_entries) <= i64::from(self.header.max_entries)
    }

    /// `FileId()`: the identifier of this file.
    pub fn file_id(&self) -> i32 {
        i32::from(self.header.this_file)
    }

    /// `NextFileId()`: the identifier of the next file, or 0 if there is none.
    pub fn next_file_id(&self) -> i32 {
        i32::from(self.header.next_file)
    }

    /// `Size()`: the size of the wrapped structure, which is the header on disk.
    pub fn size(&self) -> i32 {
        BLOCK_HEADER_SIZE
    }
}

/// Stores `header` in the buffer of `file`, and flushes the file. This is the
/// end of the `ScopedFlush` of C++. Returns false if the store failed.
fn commit_header(header: &BlockHeader, file: &mut MappedFile) -> bool {
    if !header.store_to(file) {
        return false;
    }
    file.flush();
    true
}

/// Reads the header of `file`, applies `edit` to it, and commits the result.
/// Returns `None` if the header cannot be read or stored.
fn edit_header<R>(file: &mut MappedFile, edit: impl FnOnce(&mut BlockHeader) -> R) -> Option<R> {
    let mut header = BlockHeader::from_file(file)?;
    let result = edit(&mut header);
    commit_header(&header, file).then_some(result)
}

/// `FixBlockFileHeader(file)`: restores the header of a file that may not have
/// been shut down properly. Returns false if the header cannot be fixed.
fn fix_block_file_header(file: &mut MappedFile) -> bool {
    let file_size = file.file().get_length() as i64;
    let Some(mut header) = BlockHeader::from_file(file) else {
        return false;
    };
    let fixed = fix_header_counters(file_size, &mut header);
    // The header is committed even when it cannot be fixed: C++ leaves the
    // changes in the file, and `updating` stays set for the next start.
    commit_header(&header, file);
    fixed
}

/// The work of [`fix_block_file_header`], on the copy of the header.
fn fix_header_counters(file_size: i64, header: &mut BlockHeader) -> bool {
    if file_size < i64::from(BLOCK_HEADER_SIZE) {
        return false; // file_size > 2GB is also an error.
    }
    let entry_size = header.header().entry_size;
    let max_entries = header.header().max_entries;
    let num_entries = header.header().num_entries;
    if !(MIN_HEADER_BLOCK_SIZE..=MAX_HEADER_BLOCK_SIZE).contains(&entry_size) || num_entries < 0 {
        return false;
    }

    // Make sure that we survive crashes.
    header.header.updating.set(1);
    let header_size = i64::from(BLOCK_HEADER_SIZE);
    let expected = i64::from(entry_size) * i64::from(max_entries) + header_size;
    if file_size != expected {
        let max_expected = i64::from(entry_size) * i64::from(MAX_BLOCKS) + header_size;
        if file_size < expected || header.header.empty[3] != 0 || file_size > max_expected {
            // "Unexpected file size".
            return false;
        }
        // We were in the middle of growing the file.
        let entries = (file_size - header_size) / i64::from(entry_size);
        header.header.max_entries = entries as i32;
    }

    header.fix_allocation_counters();
    let empty_blocks = i64::from(header.empty_blocks());
    let max_entries = i64::from(header.header.max_entries);
    if empty_blocks + i64::from(header.header.num_entries) > max_entries {
        header.header.num_entries = (max_entries - empty_blocks) as i32;
    }

    if !header.validate_counters() {
        return false;
    }
    header.header.updating.set(0);
    true
}

/// `GrowBlockFile(file, header)`: makes the file bigger, by 1024 blocks at most.
/// Fails if the file cannot be extended any more.
fn grow_block_file(file: &mut MappedFile) -> bool {
    let Some(header) = BlockHeader::from_file(file) else {
        return false;
    };
    let max_entries = header.header().max_entries;
    let entry_size = header.header().entry_size;
    if max_entries == MAX_BLOCKS {
        return false;
    }

    let mut new_size = max_entries.wrapping_add(1024);
    if new_size > MAX_BLOCKS {
        new_size = MAX_BLOCKS;
    }
    let new_size_bytes = i64::from(new_size) * i64::from(entry_size) + i64::from(BLOCK_HEADER_SIZE);
    let Ok(new_size_bytes) = usize::try_from(new_size_bytes) else {
        return false;
    };

    if !file.file().set_length(new_size_bytes) {
        // Most likely we are trying to truncate the file, so the header is wrong.
        let updating = header.header().updating.get();
        if updating < 10 && !fix_block_file_header(file) {
            // If we can't fix the file increase the lock guard so we'll pick it
            // on the next start and replace it.
            if let Some(broken) = BlockHeader::from_file(file) {
                broken.header.updating.set(100);
                commit_header(&broken, file);
            }
            return false;
        }
        return BlockHeader::from_file(file)
            .is_some_and(|fixed| fixed.header().max_entries >= new_size);
    }

    let mut header = header;
    {
        let _lock = FileLock::new(&header.header.updating);
        header.header.empty[3] = (new_size - max_entries) / 4; // 4 blocks entries
        header.header.max_entries = new_size;
    }
    commit_header(&header, file)
}

/// `BlockFiles`: the set of block files that the disk cache has open.
pub struct BlockFiles {
    /// `init_`: true once [`BlockFiles::init`] has succeeded.
    initialized: bool,
    /// `zero_buffer_`: the zeros that clear deleted entries.
    zero_buffer: Vec<u8>,
    /// `path_`: the folder of the backing files.
    path: PathBuf,
    /// The file system that opens, creates and deletes the files.
    fs: Rc<dyn FileSystem>,
    /// `block_files_`: the files, by index. An entry is `None` when the file
    /// is not open.
    block_files: Vec<Option<MappedFile>>,
}

impl BlockFiles {
    /// `BlockFiles(path)`. The files are used through `fs`.
    pub fn new(path: &Path, fs: Rc<dyn FileSystem>) -> Self {
        Self {
            initialized: false,
            zero_buffer: Vec::new(),
            path: path.to_path_buf(),
            fs,
            block_files: Vec::new(),
        }
    }

    /// `Init(create_files)`: opens the block files, and creates them first if
    /// `create_files` is true. Returns false if a file cannot be used.
    pub fn init(&mut self, create_files: bool) -> bool {
        if self.initialized {
            return false;
        }
        self.block_files
            .resize_with(FIRST_ADDITIONAL_BLOCK_FILE as usize, || None);
        for (i, &file_type) in BLOCK_FILE_TYPES.iter().enumerate() {
            let i = i as i32;
            if create_files && !self.create_block_file(i, file_type, true) {
                return false;
            }
            if !self.open_block_file(i as usize) {
                return false;
            }
            // Walk this chain of files removing empty ones.
            if !self.remove_empty_file(file_type) {
                return false;
            }
        }
        self.initialized = true;
        true
    }

    /// `GetFile(address)`: the file that stores `address`. It is opened if
    /// needed. Returns `None` if the address is not initialized, or if the file
    /// cannot be opened.
    pub fn get_file(&mut self, address: Addr) -> Option<&mut MappedFile> {
        let index = self.get_file_index(address)?;
        self.block_files.get_mut(index)?.as_mut()
    }

    /// `CreateBlock(block_type, block_count, block_address)`: allocates a new
    /// entry of `block_count` blocks of `block_type`, and stores its address in
    /// `block_address`. Returns false if there is no room.
    ///
    /// The C++ DCHECKs on the block type are not checked: a type that is not a
    /// block type is refused, and so is a count out of range.
    pub fn create_block(
        &mut self,
        block_type: FileType,
        block_count: i32,
        block_address: &mut Addr,
    ) -> bool {
        if !matches!(
            block_type,
            FileType::Rankings | FileType::Block256 | FileType::Block1K | FileType::Block4K
        ) {
            return false;
        }
        if !(1..=MAX_NUM_BLOCKS).contains(&block_count) {
            return false;
        }
        if !self.initialized {
            return false;
        }

        let Some(index) = self.file_for_new_block(block_type, block_count) else {
            return false;
        };
        let Some(file) = self.block_files.get_mut(index).and_then(Option::as_mut) else {
            return false;
        };
        let allocated = edit_header(file, |header: &mut BlockHeader| -> Option<(i32, i32)> {
            let index = header.create_map_block(block_count)?;
            Some((index, header.file_id()))
        });
        let Some(Some((index, file_id))) = allocated else {
            return false;
        };
        let address = Addr::from_parts(block_type, block_count, file_id, index);
        block_address.set_value(address.value());
        true
    }

    /// `DeleteBlock(address, deep)`: removes the entry at `address`. If `deep`
    /// is true, its storage is zero filled; otherwise the entry is removed but
    /// the data is not altered.
    pub fn delete_block(&mut self, address: Addr, deep: bool) {
        if !address.is_initialized() || address.is_separate_file() {
            return;
        }
        let Some(index) = self.get_file_index(address) else {
            return;
        };

        if self.zero_buffer.is_empty() {
            self.zero_buffer.resize(
                Addr::block_size_for_file_type(FileType::Block4K) as usize * 4,
                0,
            );
        }

        let block_size = address.block_size().max(0) as usize;
        let size = block_size * address.num_blocks().max(0) as usize;
        let offset =
            address.start_block().max(0) as usize * block_size + BLOCK_HEADER_SIZE as usize;
        let Some(file) = self.block_files.get_mut(index).and_then(Option::as_mut) else {
            return;
        };
        if deep {
            // A size beyond the zero buffer is not zero filled.
            if let Some(zeros) = self.zero_buffer.get(..size) {
                file.file().write(zeros, offset);
            }
        }

        let counts = edit_header(file, |header: &mut BlockHeader| {
            header.delete_map_block(address.start_block(), address.num_blocks());
            (header.header().num_entries, header.header().entry_size)
        });
        if let Some((0, entry_size)) = counts {
            // This file is now empty. Let's try to delete it.
            let mut block_type = Addr::required_file_type(entry_size);
            if Addr::block_size_for_file_type(FileType::Rankings) == entry_size {
                block_type = FileType::Rankings;
            }
            // Failures are ignored.
            self.remove_empty_file(block_type);
        }
    }

    /// `CloseFiles()`: closes all the files, and sets the object to its state
    /// before [`BlockFiles::init`]. The cache is being purged.
    pub fn close_files(&mut self) {
        self.initialized = false;
        self.block_files.clear();
    }

    /// `IsValid(address)`: true if the blocks at `address` are in use. It is
    /// only for debugging, and it always returns true in a release build, as in
    /// C++ with `NDEBUG`. The C++ `read_contents` check is never enabled, so it
    /// is not ported.
    pub fn is_valid(&mut self, address: Addr) -> bool {
        if !cfg!(debug_assertions) {
            return true;
        }
        if !address.is_initialized() || address.is_separate_file() {
            return false;
        }
        let Some(file) = self.get_file(address) else {
            return false;
        };
        BlockHeader::from_file(file).is_some_and(|header| {
            header.used_map_block(address.start_block(), address.num_blocks())
        })
    }

    /// `CreateBlockFile(index, file_type, force)`: creates the file `index`, with
    /// an empty header for blocks of `file_type`. `force` replaces an existing
    /// file; otherwise the file must not exist.
    fn create_block_file(&self, index: i32, file_type: FileType, force: bool) -> bool {
        let name = self.name(index);
        if force {
            // `FLAG_CREATE_ALWAYS`: a missing file is not an error here.
            let _removed = self.fs.delete_file(&name);
        }
        let mut file = File::from_file(self.fs.open_file(&name, FLAG_CREATE | FLAG_WRITE));
        if !file.is_valid() {
            return false;
        }

        let header = BlockFileHeader {
            magic: BLOCK_MAGIC,
            version: BLOCK_VERSION2,
            this_file: index as i16,
            entry_size: Addr::block_size_for_file_type(file_type),
            ..Default::default()
        };
        file.write(&header.to_bytes(), 0)
    }

    /// `OpenBlockFile(index)`: opens the file `index`, and checks its header.
    /// The file is fixed if it was not shut down properly. Returns false if the
    /// file is not usable.
    fn open_block_file(&mut self, index: usize) -> bool {
        if self.block_files.len() <= index {
            self.block_files.resize_with(index + 1, || None);
        }

        let name = self.name(index as i32);
        let mut file = MappedFile::new();
        if !file.init(self.fs.as_ref(), &name, BLOCK_FILE_HEADER_DISK_SIZE) {
            return false;
        }

        let file_len = file.file().get_length();
        if file_len < BLOCK_FILE_HEADER_DISK_SIZE {
            return false; // "File too small".
        }

        let Some(header) = BlockHeader::from_file(&file) else {
            return false;
        };
        if BLOCK_MAGIC != header.header().magic || BLOCK_VERSION2 != header.header().version {
            return false; // "Invalid file version or magic".
        }

        if header.header().updating.get() != 0 || !header.validate_counters() {
            // Last instance was not properly shutdown, or counters are out of sync.
            if !fix_block_file_header(&mut file) {
                return false; // "Unable to fix block file".
            }
        }

        let Some(header) = BlockHeader::from_file(&file) else {
            return false;
        };
        let expected_len = i64::from(header.header().max_entries)
            * i64::from(header.header().entry_size)
            + i64::from(BLOCK_HEADER_SIZE);
        if (file_len as i64) < expected_len {
            return false; // "File too small".
        }

        if index == 0 {
            // Load the links file into memory.
            if !file.preload() {
                return false;
            }
        }

        file.flush();
        self.block_files[index] = Some(file);
        true
    }

    /// `FileForNewBlock(block_type, block_count)`: the index of the file that
    /// gets the new block. The file is grown, or the next file of the chain is
    /// used, as needed.
    fn file_for_new_block(&mut self, block_type: FileType, block_count: i32) -> Option<usize> {
        let mut index = (block_type as usize).checked_sub(1)?;
        loop {
            let file = self.block_files.get_mut(index)?.as_mut()?;
            let header = BlockHeader::from_file(file)?;
            if !header.need_to_grow_block_file(block_count) {
                break;
            }
            if header.header().max_entries == MAX_BLOCKS {
                index = self.next_file(index)?;
                continue;
            }
            if !grow_block_file(file) {
                return None;
            }
            break;
        }
        Some(index)
    }

    /// `NextFile(file)`: the file after `index` in its chain. The chain is
    /// extended with a new file if it ends here.
    fn next_file(&mut self, index: usize) -> Option<usize> {
        let mut header = BlockHeader::from_file(self.block_files.get(index)?.as_ref()?)?;
        let mut new_file = header.header().next_file;
        if new_file == 0 {
            // RANKINGS is not reported as a type for small entries, but we may be
            // extending the rankings block file.
            let entry_size = header.header().entry_size;
            let mut file_type = Addr::required_file_type(entry_size);
            if entry_size == Addr::block_size_for_file_type(FileType::Rankings) {
                file_type = FileType::Rankings;
            }

            new_file = self.create_next_block_file(file_type);
            if new_file == 0 {
                return None;
            }

            {
                let _lock = FileLock::new(&header.header.updating);
                header.header.next_file = new_file;
            }
            let file = self.block_files.get_mut(index)?.as_mut()?;
            if !commit_header(&header, file) {
                return None;
            }
        }

        // Only the block_file argument is relevant for what we want.
        self.get_file_index(Addr::from_parts(
            FileType::Block256,
            1,
            i32::from(new_file),
            0,
        ))
    }

    /// `CreateNextBlockFile(block_type)`: creates the first free file index for
    /// `block_type`. Returns 0 if no file can be created.
    fn create_next_block_file(&self, block_type: FileType) -> i16 {
        for i in FIRST_ADDITIONAL_BLOCK_FILE..=MAX_BLOCK_FILE {
            if self.create_block_file(i32::from(i), block_type, false) {
                return i;
            }
        }
        0
    }

    /// `RemoveEmptyFile(block_type)`: walks the chain of files for `block_type`,
    /// and deletes the ones that are empty. Returns false if the chain cannot be
    /// read.
    fn remove_empty_file(&mut self, block_type: FileType) -> bool {
        let Some(mut current) = (block_type as usize).checked_sub(1) else {
            return false;
        };
        loop {
            let Some(header) = self
                .block_files
                .get(current)
                .and_then(Option::as_ref)
                .and_then(BlockHeader::from_file)
            else {
                return false;
            };
            let next_index = header.header().next_file;
            if next_index == 0 {
                return true;
            }

            // Only the block_file argument is relevant for what we want.
            let Some(next) = self.get_file_index_for_chain(next_index) else {
                return false;
            };
            let Some(next_header) = self
                .block_files
                .get(next)
                .and_then(Option::as_ref)
                .and_then(BlockHeader::from_file)
            else {
                return false;
            };

            if next_header.header().num_entries == 0 {
                // Delete next_file and remove it from the chain.
                let mut unlinked = header;
                unlinked.header.next_file = next_header.header().next_file;
                let Some(file) = self.block_files.get_mut(current).and_then(Option::as_mut) else {
                    return false;
                };
                commit_header(&unlinked, file);

                // Release the old handle, so that the file is unmapped before it
                // is deleted.
                if let Some(slot) = self.block_files.get_mut(next) {
                    *slot = None;
                }
                let name = self.name(i32::from(next_index));
                // A failure is logged in C++, and is otherwise ignored.
                let _deleted = self.fs.delete_file(&name);
                continue;
            }
            current = next;
        }
    }

    /// The index of the file `next_index` of a chain, opened if needed.
    fn get_file_index_for_chain(&mut self, next_index: i16) -> Option<usize> {
        self.get_file_index(Addr::from_parts(
            FileType::Block256,
            1,
            i32::from(next_index),
            0,
        ))
    }

    /// `GetFile`, for the index of the file of `address`. The file is opened if
    /// needed.
    fn get_file_index(&mut self, address: Addr) -> Option<usize> {
        if !address.is_initialized() {
            return None;
        }
        let index = usize::try_from(address.file_number()).ok()?;
        if !matches!(self.block_files.get(index), Some(Some(_))) && !self.open_block_file(index) {
            return None;
        }
        matches!(self.block_files.get(index), Some(Some(_))).then_some(index)
    }

    /// `Name(index)`: the path of the file `index`.
    fn name(&self, index: i32) -> PathBuf {
        self.path.join(format!("{BLOCK_NAME}{index}"))
    }
}

impl Drop for BlockFiles {
    /// `~BlockFiles()`: closes the files.
    fn drop(&mut self) {
        self.close_files();
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use net_disk_cache_s1::basic_cache_file::BasicCacheFile;
    use net_disk_cache_s1::blockfile::disk_format_base::BLOCK_HEADER_SIZE;
    use net_disk_cache_s1::blockfile::file::FLAG_WRITE;
    use net_http_s4::cache_file::CacheFile;
    use net_http_s4::disk_cache::{
        FileEnumerationEntry, FileError, FileInfo, FileSystem, SimpleFileEnumerator,
    };

    use super::{BlockFiles, BlockHeader, FLAG_CREATE};
    use net_disk_cache_s1::blockfile::addr::{Addr, FileType};

    /// The file system of the tests: the real one, through `std::fs`.
    struct OsFileSystem;

    impl FileSystem for OsFileSystem {
        fn create_directory(&self, path: &Path) -> bool {
            std::fs::create_dir_all(path).is_ok()
        }

        fn path_exists(&self, path: &Path) -> bool {
            std::fs::metadata(path).is_ok()
        }

        fn directory_exists(&self, path: &Path) -> bool {
            std::fs::metadata(path).is_ok_and(|metadata| metadata.is_dir())
        }

        fn open_file(&self, path: &Path, flags: u32) -> Box<dyn CacheFile> {
            let mut options = std::fs::OpenOptions::new();
            options.read(true).write(flags & FLAG_WRITE != 0);
            if flags & FLAG_CREATE != 0 {
                options.create_new(true);
            }
            Box::new(BasicCacheFile::new(options.open(path)))
        }

        fn delete_file(&self, path: &Path) -> bool {
            std::fs::remove_file(path).is_ok()
        }

        fn simple_cache_delete_file(&self, path: &Path) -> bool {
            self.delete_file(path)
        }

        fn replace_file(&self, from_path: &Path, to_path: &Path, error: &mut FileError) -> bool {
            match std::fs::rename(from_path, to_path) {
                Ok(()) => true,
                Err(_) => {
                    *error = FileError(-1);
                    false
                }
            }
        }

        fn get_file_info(&self, path: &Path) -> Option<FileInfo> {
            let file = std::fs::OpenOptions::new().read(true).open(path);
            let mut cache_file = BasicCacheFile::new(file);
            let mut info = FileInfo::default();
            cache_file.get_info(&mut info).then_some(info)
        }

        fn enumerate_files(&self, _path: &Path) -> Box<dyn SimpleFileEnumerator> {
            Box::new(NoFiles)
        }

        fn cleanup_directory(&self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
            callback(std::fs::remove_dir_all(path).is_ok());
        }
    }

    /// An enumerator that lists no files. The tests do not enumerate.
    struct NoFiles;

    impl SimpleFileEnumerator for NoFiles {
        fn next(&mut self) -> Option<FileEnumerationEntry> {
            None
        }

        fn has_error(&self) -> bool {
            false
        }
    }

    /// A folder that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "net-disk-cache-s4-block-files-{name}-{}",
                std::process::id()
            ));
            let _removed = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create the test folder");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _removed = std::fs::remove_dir_all(&self.0);
        }
    }

    fn new_files(dir: &TempDir) -> BlockFiles {
        BlockFiles::new(&dir.0, Rc::new(OsFileSystem))
    }

    /// `NumberOfFiles(path)`: the number of files in `path`.
    fn count_files(path: &Path) -> usize {
        std::fs::read_dir(path)
            .expect("read the test folder")
            .filter(|entry| entry.as_ref().is_ok_and(|entry| entry.path().is_file()))
            .count()
    }

    fn header_of(files: &mut BlockFiles, address: Addr) -> BlockHeader {
        let file = files.get_file(address).expect("the file of the address");
        BlockHeader::from_file(file).expect("the header of the file")
    }

    fn put_header(files: &mut BlockFiles, address: Addr, header: &BlockHeader) {
        let file = files.get_file(address).expect("the file of the address");
        assert!(header.store_to(file));
    }

    /// A small deterministic generator, in place of the random generator of C++.
    fn next_random(state: &mut u64) -> u32 {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (*state >> 33) as u32
    }

    #[test]
    fn block_files_grow() {
        let dir = TempDir::new("grow");
        let mut files = new_files(&dir);
        assert!(files.init(true));

        const MAX_SIZE: usize = 35000;
        const NUMBER_OF_FILES: usize = 6;
        let mut address = vec![Addr::new(); MAX_SIZE];

        // Fill up the 32-byte block file (use three files).
        for addr in address.iter_mut() {
            assert!(files.create_block(FileType::Rankings, 4, addr));
        }
        assert_eq!(NUMBER_OF_FILES, count_files(&dir.0));

        // Make sure we don't keep adding files.
        for i in (0..MAX_SIZE * 4).step_by(2) {
            let target = i % MAX_SIZE;
            files.delete_block(address[target], false);
            assert!(files.create_block(FileType::Rankings, 4, &mut address[target]));
        }
        assert_eq!(NUMBER_OF_FILES, count_files(&dir.0));
    }

    #[test]
    fn block_files_shrink() {
        let dir = TempDir::new("shrink");
        let mut files = new_files(&dir);
        assert!(files.init(true));

        const MAX_SIZE: usize = 35000;
        let mut address = vec![Addr::new(); MAX_SIZE];
        for addr in address.iter_mut() {
            assert!(files.create_block(FileType::Rankings, 4, addr));
        }

        // Now delete all the blocks, so that we can delete the two extra files.
        for addr in &address {
            files.delete_block(*addr, false);
        }
        assert_eq!(4, count_files(&dir.0));
    }

    #[test]
    fn block_files_recover() {
        let dir = TempDir::new("recover");
        let mut files = new_files(&dir);
        assert!(files.init(true));

        const NUM_ENTRIES: usize = 2000;
        let mut entries = vec![Addr::new(); NUM_ENTRIES];
        let mut rng = 1u64;
        for entry in entries.iter_mut() {
            let size = (next_random(&mut rng) % 4 + 1) as i32;
            assert!(files.create_block(FileType::Rankings, size, entry));
        }

        for _ in 0..NUM_ENTRIES {
            let source1 = next_random(&mut rng) as usize % NUM_ENTRIES;
            let source2 = next_random(&mut rng) as usize % NUM_ENTRIES;
            entries.swap(source1, source2);
        }

        for entry in entries.iter().take(NUM_ENTRIES / 2) {
            files.delete_block(*entry, false);
        }

        // At this point, there are NUM_ENTRIES / 2 entries on the file, randomly
        // distributed both on location and size.
        let address = entries[NUM_ENTRIES / 2];
        let header = header_of(&mut files, address);
        assert_eq!(0, header.header().updating.get());
        let max_entries = header.header().max_entries;
        let empty = header.header().empty;

        // Corrupt the file.
        let mut corrupt = header;
        corrupt.header_mut().max_entries = 0;
        corrupt.header_mut().empty = [0; 4];
        corrupt.header_mut().updating.set(-1);
        put_header(&mut files, address, &corrupt);

        files.close_files();
        assert!(files.init(false));

        // The file must have been fixed.
        let fixed = header_of(&mut files, address);
        assert_eq!(0, fixed.header().updating.get());
        assert_eq!(max_entries, fixed.header().max_entries);
        assert_eq!(empty, fixed.header().empty);
    }

    #[test]
    fn block_files_zero_size_file() {
        let dir = TempDir::new("zero-size");
        let mut files = new_files(&dir);
        assert!(files.init(true));

        let filename = files.name(0);
        files.close_files();
        // Truncate one of the files.
        std::fs::OpenOptions::new()
            .write(true)
            .open(&filename)
            .expect("open the file")
            .set_len(0)
            .expect("truncate the file");

        // Initializing should fail, not crash.
        assert!(!files.init(false));
    }

    #[test]
    fn block_files_truncated_file() {
        let dir = TempDir::new("truncated");
        let mut files = new_files(&dir);
        assert!(files.init(true));
        let mut address = Addr::new();
        assert!(files.create_block(FileType::Rankings, 2, &mut address));

        let filename = files.name(0);
        files.close_files();
        // Truncate one of the files.
        std::fs::OpenOptions::new()
            .write(true)
            .open(&filename)
            .expect("open the file")
            .set_len(15000)
            .expect("truncate the file");

        // Initializing should fail, not crash.
        assert!(!files.init(false));
    }

    #[test]
    fn block_files_counters() {
        let dir = TempDir::new("counters");
        let mut files = new_files(&dir);
        assert!(files.init(true));

        // Create a block of size 2.
        let mut address = Addr::new();
        assert!(files.create_block(FileType::Rankings, 2, &mut address));
        assert_eq!(0, header_of(&mut files, address).header().updating.get());

        // Alter the counters so that the free space doesn't add up.
        let mut header = header_of(&mut files, address);
        header.header_mut().empty[2] = 50; // 50 free blocks of size 3.
        put_header(&mut files, address, &header);
        files.close_files();

        assert!(files.init(false));
        // The file must have been fixed.
        assert_eq!(0, header_of(&mut files, address).header().empty[2]);

        // Change the number of entries.
        let mut header = header_of(&mut files, address);
        header.header_mut().num_entries = 3;
        header.header_mut().updating.set(1);
        put_header(&mut files, address, &header);
        files.close_files();

        assert!(files.init(false));
        // The file must have been "fixed".
        assert_eq!(2, header_of(&mut files, address).header().num_entries);

        // Change the number of entries.
        let mut header = header_of(&mut files, address);
        header.header_mut().num_entries = -1;
        header.header_mut().updating.set(1);
        put_header(&mut files, address, &header);
        files.close_files();

        // Detect the error.
        assert!(!files.init(false));
    }

    #[test]
    fn block_files_invalid_file() {
        let dir = TempDir::new("invalid");
        let mut files = new_files(&dir);
        assert!(files.init(true));

        // Let's access block 10 of file 5. (There is no file).
        let addr = Addr::from_parts(FileType::Block256, 1, 5, 10);
        assert!(files.get_file(addr).is_none());

        // Let's create an invalid file.
        let filename = files.name(5);
        let header = vec![b'a'; BLOCK_HEADER_SIZE as usize];
        std::fs::write(&filename, header).expect("write the invalid file");

        assert!(files.get_file(addr).is_none());

        // The file should not have been changed (it is still invalid).
        assert!(files.get_file(addr).is_none());
    }

    #[test]
    fn allocation_map() {
        let dir = TempDir::new("allocation-map");
        let mut files = new_files(&dir);
        assert!(files.init(true));

        // Create a bunch of entries.
        const SIZE: usize = 100;
        let mut address = vec![Addr::new(); SIZE];
        for (i, addr) in address.iter_mut().enumerate() {
            let block_size = (i % 4 + 1) as i32;
            assert!(files.create_block(FileType::Block1K, block_size, addr));
            assert_eq!(FileType::Block1K, addr.file_type());
            assert_eq!(block_size, addr.num_blocks());
            let start = addr.start_block();
            assert_eq!(start / 4, (start + block_size - 1) / 4);
        }
        for addr in &address {
            assert!(files.is_valid(*addr));
        }

        // The first part of the allocation map should be completely filled. We
        // used 10 bits per each four entries, so 250 bits total.
        let map_bytes = |files: &mut BlockFiles| -> Vec<u8> {
            header_of(files, address[0])
                .header()
                .allocation_map
                .iter()
                .flat_map(|word| word.to_le_bytes())
                .collect()
        };
        let buffer = map_bytes(&mut files);
        for &byte in buffer.iter().take(29) {
            assert_eq!(0xff, byte);
        }

        for addr in &address {
            files.delete_block(*addr, false);
        }

        // The allocation map should be empty.
        let buffer = map_bytes(&mut files);
        for &byte in buffer.iter().take(50) {
            assert_eq!(0, byte);
        }
    }
}
