// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/storage_block.h` and
//! `storage_block-inl.h`: one block, or a run of blocks, of typed data that is
//! stored in a block file.
//!
//! The C++ template keeps the data in memory as `T` and loads and stores it
//! through the bytes of that memory. Safe Rust cannot give a `[u8]` view of a
//! `T` that is not `#[repr(C)]` plain data, so this port does two things:
//!
//! - The data is a `Vec<T>` shared through [`SharedData`], an
//!   `Rc<RefCell<Vec<T>>>`. Sharing data between blocks is sharing that `Rc`.
//!   [`StorageBlock::data`] returns a `RefMut` to the first element, in place of
//!   the C++ `T*`.
//! - Loading and storing go through the on-disk image of the data, which
//!   [`StorageBlockType`] converts to and from. The [`FileBlock`] view of the
//!   block is that image, not the typed data.

use std::cell::{RefCell, RefMut};
use std::rc::Rc;

use net_disk_cache_s1::blockfile::addr::Addr;
use net_disk_cache_s1::blockfile::disk_format::{EntryStore, RankingsNode};
use net_disk_cache_s1::blockfile::file::FileIoCallback;
use net_disk_cache_s1::blockfile::file_block::FileBlock;
use net_disk_cache_s1::blockfile::mapped_file::MappedFile;

/// The data of a [`StorageBlock`], shared with other blocks that point at it.
pub type SharedData<T> = Rc<RefCell<Vec<T>>>;

/// The requirements of the C++ `T` of `StorageBlock<T>`: a type that is stored
/// as its on-disk image, and whose first field of the image is `self_hash`.
pub trait StorageBlockType: Clone {
    /// `sizeof(T)`: the size of one `T` on disk.
    const DISK_SIZE: usize;
    /// `offsetof(T, self_hash)`: the bytes before `self_hash` are hashed.
    const SELF_HASH_OFFSET: usize;

    /// A zeroed `T`, as `HeapArray<T>::WithSize` makes it.
    fn zeroed() -> Self;
    /// The on-disk image, `DISK_SIZE` bytes.
    fn to_disk_bytes(&self) -> Vec<u8>;
    /// Reads the image of a `T`. Returns `None` if `data` is too short.
    fn from_disk_bytes(data: &[u8]) -> Option<Self>;
    /// `self_hash`.
    fn self_hash(&self) -> u32;
    /// Sets `self_hash`.
    fn set_self_hash(&mut self, hash: u32);
}

impl StorageBlockType for EntryStore {
    const DISK_SIZE: usize = net_disk_cache_s1::blockfile::disk_format::ENTRY_STORE_SIZE;
    const SELF_HASH_OFFSET: usize = 92;

    fn zeroed() -> Self {
        EntryStore::default()
    }
    fn to_disk_bytes(&self) -> Vec<u8> {
        self.to_bytes()
    }
    fn from_disk_bytes(data: &[u8]) -> Option<Self> {
        EntryStore::from_bytes(data)
    }
    fn self_hash(&self) -> u32 {
        self.self_hash
    }
    fn set_self_hash(&mut self, hash: u32) {
        self.self_hash = hash;
    }
}

impl StorageBlockType for RankingsNode {
    const DISK_SIZE: usize = net_disk_cache_s1::blockfile::disk_format::RANKINGS_NODE_DISK_SIZE;
    const SELF_HASH_OFFSET: usize = 32;

    fn zeroed() -> Self {
        RankingsNode::default()
    }
    fn to_disk_bytes(&self) -> Vec<u8> {
        self.to_bytes()
    }
    fn from_disk_bytes(data: &[u8]) -> Option<Self> {
        RankingsNode::from_bytes(data)
    }
    fn self_hash(&self) -> u32 {
        self.self_hash
    }
    fn set_self_hash(&mut self, hash: u32) {
        self.self_hash = hash;
    }
}

/// `base::PersistentHash` of `base/hash/hash.cc`: SuperFastHash.
///
/// `net-disk-cache-s2` has the same function, but it is private there, so it
/// is copied here.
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
            let last = rem.first().copied().unwrap_or(0) as i8 as i32 as u32;
            hash = hash.wrapping_add(last);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    // Force "avalanching" of the final bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

/// `StorageBlock<T>`: a block of `T` values stored on a block file, with the
/// memory that holds them.
///
/// The memory is either owned by this object, or shared with another object
/// through [`StorageBlock::set_data`].
pub struct StorageBlock<T: StorageBlockType> {
    /// `owned_data_`: the memory this object allocated, if it has any.
    owned_data: Option<SharedData<T>>,
    /// `data_`: the memory in use. It is `owned_data` or memory of another
    /// object.
    data: Option<SharedData<T>>,
    /// `file_`: the file the block is loaded from and stored to.
    file: Option<Rc<RefCell<MappedFile>>>,
    /// `address_`: the address of the block in the file.
    address: Addr,
    /// `modified_`: the data changed and is not stored yet.
    modified: bool,
    /// The on-disk image of the data, used for `Load` and `Store`. It is what
    /// [`FileBlock::as_span`] returns.
    image: Vec<u8>,
}

impl<T: StorageBlockType> StorageBlock<T> {
    /// `StorageBlock(MappedFile* file, Addr address)`.
    pub fn new(file: Option<Rc<RefCell<MappedFile>>>, address: Addr) -> Self {
        debug_assert!(address.num_blocks() != 0);
        debug_assert!(!address.is_initialized() || T::DISK_SIZE == address.block_size() as usize);
        Self {
            owned_data: None,
            data: None,
            file,
            address,
            modified: false,
            image: Vec::new(),
        }
    }

    /// `~StorageBlock()`: stores the data if it was modified, then deletes the
    /// data. The C++ destructor ignores the result of `Store`, and so does
    /// this.
    fn drop_data(&mut self) {
        if self.modified {
            let _ = self.store();
        }
        self.delete_data();
    }

    /// `CopyFrom(other)`: copies the data of `other` into this block. Neither
    /// block may be modified. The C++ comment says this only makes sense for a
    /// single-block entry.
    pub fn copy_from(&mut self, other: &mut StorageBlock<T>) {
        debug_assert!(!self.modified);
        debug_assert!(!other.modified);
        self.discard();
        self.address = other.address;
        self.file = other.file.clone();
        let value = other.data().clone();
        *self.data() = value;
    }

    /// `LazyInit(file, address)`: sets the file and the address of a block that
    /// was made without them. Returns true.
    pub fn lazy_init(&mut self, file: Rc<RefCell<MappedFile>>, address: Addr) -> bool {
        debug_assert!(self.file.is_none() && !self.address.is_initialized());
        self.file = Some(file);
        self.address.set_value(address.value());
        debug_assert!(T::DISK_SIZE == address.block_size() as usize);
        true
    }

    /// `SetData(other)`: makes this block use the memory of `other` instead of
    /// its own. `None` is an empty span, and so is an empty vector: the block
    /// then has no data, and [`StorageBlock::data`] allocates its own.
    pub fn set_data(&mut self, other: Option<SharedData<T>>) {
        debug_assert!(!self.modified);
        self.delete_data();
        self.data = other.filter(|shared| !shared.borrow().is_empty());
    }

    /// `Discard()`: deletes the data, even if it was modified and not stored.
    /// The data must be owned by this object. The C++ `NOTREACHED` for shared
    /// data is a `debug_assert!` here.
    pub fn discard(&mut self) {
        if self.data.is_none() {
            return;
        }
        debug_assert!(self.owned_data.is_some());
        self.delete_data();
        self.modified = false;
    }

    /// `StopSharingData()`: stops using memory of another object. Memory that
    /// this object owns is kept.
    pub fn stop_sharing_data(&mut self) {
        if self.data.is_none() || self.owned_data.is_some() {
            return;
        }
        debug_assert!(!self.modified);
        self.data = None;
    }

    /// `set_modified()`: the data is stored when this object is dropped.
    pub fn set_modified(&mut self) {
        debug_assert!(self.data.is_some());
        self.modified = true;
    }

    /// `clear_modified()`: the data is not stored when this object is dropped.
    pub fn clear_modified(&mut self) {
        self.modified = false;
    }

    /// `modified()`.
    pub fn modified(&self) -> bool {
        self.modified
    }

    /// `Data()`: the first `T` of the data. The data is allocated if there is
    /// none.
    ///
    /// The returned guard borrows the data, so it must be dropped before
    /// another call on this block, or on another block that shares the data,
    /// that loads, stores or changes the data. Otherwise that call panics.
    pub fn data(&mut self) -> RefMut<'_, T> {
        let shared = match self.data.take() {
            Some(shared) => self.data.insert(shared),
            None => self.allocate_data(),
        };
        RefMut::map(shared.borrow_mut(), |v| &mut v[0])
    }

    /// `AllData()`: the memory of all the blocks, shared with the caller. `None`
    /// if there is no memory. The C++ `span` is shared by handle here.
    pub fn all_data(&self) -> Option<SharedData<T>> {
        self.data.clone()
    }

    /// `HasData()`: true if there is memory for the data.
    pub fn has_data(&self) -> bool {
        self.data.is_some()
    }

    /// `VerifyHash()`: true if the hash in the data is 0, which means it is not
    /// set, or it is the hash of the data.
    ///
    /// # Panics
    ///
    /// If there is no data.
    pub fn verify_hash(&self) -> bool {
        let stored = self.first_self_hash();
        let hash = self.calculate_hash();
        stored == 0 || stored == hash
    }

    /// `own_data()`: true if this object owns the data memory, false if it is
    /// shared.
    pub fn own_data(&self) -> bool {
        self.owned_data.is_some()
    }

    /// `address()`.
    pub fn address(&self) -> Addr {
        self.address
    }

    /// `Load()`: reads the block from the file into the data. Returns false if
    /// there is no file, or the read fails.
    pub fn load(&mut self) -> bool {
        if let Some(file) = self.file.clone() {
            if self.data.is_none() {
                self.allocate_data();
            }
            self.image.resize(self.image_len(), 0);
            if file.borrow_mut().load(self) && self.copy_image_to_data() {
                self.modified = false;
                return true;
            }
        }
        // LOG(WARNING) "Failed data load."
        false
    }

    /// `Store()`: sets the hash of the first `T`, then writes the data to the
    /// file. Returns false if there is no file or no data, or the write fails.
    pub fn store(&mut self) -> bool {
        if let Some(file) = self.file.clone() {
            if self.data.is_some() {
                let hash = self.calculate_hash();
                self.set_first_self_hash(hash);
                self.image.resize(self.image_len(), 0);
                self.copy_data_to_image();
                if file.borrow_mut().store(self) {
                    self.modified = false;
                    return true;
                }
            }
        }
        // LOG(ERROR) "Failed data store."
        false
    }

    /// `Load(callback, completed)`: reads the block with the asynchronous read of
    /// the file. With a callback, the read is done now and its reply is posted
    /// to the file's reply runner, and `completed` is false. The data is copied
    /// from the image when the read is done, which is before the callback runs.
    /// Returns false if there is no file, or the read fails.
    pub fn load_with_callback(
        &mut self,
        callback: Option<Rc<dyn FileIoCallback>>,
        completed: Option<&mut bool>,
    ) -> bool {
        if let Some(file) = self.file.clone() {
            if self.data.is_none() {
                self.allocate_data();
            }
            self.image.resize(self.image_len(), 0);
            let offset = self.file_offset(&file);
            let read =
                file.borrow_mut()
                    .file()
                    .read_async(&mut self.image, offset, callback, completed);
            if read && self.copy_image_to_data() {
                self.modified = false;
                return true;
            }
        }
        // LOG(WARNING) "Failed data load."
        false
    }

    /// `Store(callback, completed)`: writes the block with the asynchronous
    /// write of the file. See [`StorageBlock::load_with_callback`].
    /// Returns false if there is no file or no data, or the write fails.
    pub fn store_with_callback(
        &mut self,
        callback: Option<Rc<dyn FileIoCallback>>,
        completed: Option<&mut bool>,
    ) -> bool {
        if let Some(file) = self.file.clone() {
            if self.data.is_some() {
                let hash = self.calculate_hash();
                self.set_first_self_hash(hash);
                self.image.resize(self.image_len(), 0);
                self.copy_data_to_image();
                let offset = self.file_offset(&file);
                let written =
                    file.borrow_mut()
                        .file()
                        .write_async(&self.image, offset, callback, completed);
                if written {
                    self.modified = false;
                    return true;
                }
            }
        }
        // LOG(ERROR) "Failed data store."
        false
    }

    /// The offset of the block in the file: the block offset, after the mapped
    /// region. This is what `MappedFile::load` and `store` compute.
    fn file_offset(&self, file: &Rc<RefCell<MappedFile>>) -> usize {
        let view_size = file.borrow().buffer().map_or(0, <[u8]>::len);
        (FileBlock::offset(self) as usize).wrapping_add(view_size)
    }

    /// `AllocateData()`: allocates the memory of the data, zeroed. A block has at
    /// least one `T`, since the C++ `num_blocks()` is at least one.
    fn allocate_data(&mut self) -> &mut SharedData<T> {
        debug_assert!(self.data.is_none());
        let count = self.address.num_blocks().max(1) as usize;
        let shared: SharedData<T> = Rc::new(RefCell::new(vec![T::zeroed(); count]));
        self.owned_data = Some(shared.clone());
        self.data.insert(shared)
    }

    /// `DeleteData()`: drops the memory this object has, and the reference to
    /// shared memory.
    fn delete_data(&mut self) {
        self.data = None;
        self.owned_data = None;
    }

    /// The length of the on-disk image of all the blocks of this object.
    fn image_len(&self) -> usize {
        (self.address.num_blocks().max(1) as usize) * T::DISK_SIZE
    }

    /// `CalculateHash()`: the hash of the bytes of the first `T` before
    /// `self_hash`.
    ///
    /// # Panics
    ///
    /// If there is no data.
    fn calculate_hash(&self) -> u32 {
        assert!(self.data.is_some(), "StorageBlock: no data to hash");
        let bytes = self
            .data
            .as_ref()
            .and_then(|shared| shared.borrow().first().map(T::to_disk_bytes))
            .unwrap_or_default();
        persistent_hash(bytes.get(..T::SELF_HASH_OFFSET).unwrap_or(&[]))
    }

    /// The `self_hash` of the first `T`, or 0 when there is no data.
    fn first_self_hash(&self) -> u32 {
        self.data
            .as_ref()
            .and_then(|shared| shared.borrow().first().map(T::self_hash))
            .unwrap_or(0)
    }

    /// Sets `self_hash` of the first `T`.
    fn set_first_self_hash(&mut self, hash: u32) {
        if let Some(shared) = self.data.as_ref() {
            if let Some(first) = shared.borrow_mut().first_mut() {
                first.set_self_hash(hash);
            }
        }
    }

    /// Reads the image into the data. Returns false if an element of the image
    /// does not read.
    fn copy_image_to_data(&mut self) -> bool {
        let Some(shared) = self.data.as_ref() else {
            return false;
        };
        let mut data = shared.borrow_mut();
        for (slot, chunk) in data.iter_mut().zip(self.image.chunks_exact(T::DISK_SIZE)) {
            let Some(value) = T::from_disk_bytes(chunk) else {
                return false;
            };
            *slot = value;
        }
        true
    }

    /// Writes the data to the image.
    fn copy_data_to_image(&mut self) {
        let Some(shared) = self.data.as_ref() else {
            return;
        };
        let data = shared.borrow();
        for (chunk, value) in self.image.chunks_exact_mut(T::DISK_SIZE).zip(data.iter()) {
            let bytes = value.to_disk_bytes();
            let n = bytes.len().min(chunk.len());
            chunk[..n].copy_from_slice(&bytes[..n]);
        }
    }
}

impl<T: StorageBlockType> FileBlock for StorageBlock<T> {
    /// `as_span()`: the on-disk image of the blocks, for [`MappedFile::load`]
    /// and [`MappedFile::store`]. It is not the typed data.
    fn as_span(&mut self) -> &mut [u8] {
        &mut self.image
    }

    /// `offset()`: the byte offset of the block in the file.
    fn offset(&self) -> i32 {
        self.address
            .start_block()
            .wrapping_mul(self.address.block_size())
    }
}

impl<T: StorageBlockType> Drop for StorageBlock<T> {
    fn drop(&mut self) {
        self.drop_data();
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, OpenOptions};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use net_disk_cache_s1::basic_cache_file::BasicCacheFile;
    use net_http_s4::cache_file::CacheFile;
    use net_http_s4::disk_cache::{
        FileEnumerationEntry, FileError, FileInfo, FileSystem, SimpleFileEnumerator,
    };

    use super::*;

    /// The file system of the tests: the real one, with the calls that the
    /// tests need.
    struct OsFileSystem;

    impl FileSystem for OsFileSystem {
        fn create_directory(&self, path: &Path) -> bool {
            fs::create_dir_all(path).is_ok()
        }

        fn path_exists(&self, path: &Path) -> bool {
            fs::metadata(path).is_ok()
        }

        fn directory_exists(&self, path: &Path) -> bool {
            fs::metadata(path).is_ok_and(|metadata| metadata.is_dir())
        }

        fn open_file(&self, path: &Path, _flags: u32) -> Box<dyn CacheFile> {
            // The tests only need the read and write flags, which are always set.
            let file = OpenOptions::new().read(true).write(true).open(path);
            Box::new(BasicCacheFile::new(file))
        }

        fn delete_file(&self, path: &Path) -> bool {
            fs::remove_file(path).is_ok()
        }

        fn simple_cache_delete_file(&self, path: &Path) -> bool {
            fs::remove_file(path).is_ok()
        }

        fn replace_file(&self, from_path: &Path, to_path: &Path, error: &mut FileError) -> bool {
            match fs::rename(from_path, to_path) {
                Ok(()) => true,
                Err(_) => {
                    *error = FileError(-1);
                    false
                }
            }
        }

        fn get_file_info(&self, path: &Path) -> Option<FileInfo> {
            let file = OpenOptions::new().read(true).open(path);
            let mut cache_file = BasicCacheFile::new(file);
            let mut info = FileInfo::default();
            cache_file.get_info(&mut info).then_some(info)
        }

        fn enumerate_files(&self, path: &Path) -> Box<dyn SimpleFileEnumerator> {
            match fs::read_dir(path) {
                Ok(entries) => {
                    let mut paths: Vec<PathBuf> =
                        entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
                    paths.reverse();
                    Box::new(Listing {
                        paths,
                        has_error: false,
                    })
                }
                Err(_) => Box::new(Listing {
                    paths: Vec::new(),
                    has_error: true,
                }),
            }
        }

        fn cleanup_directory(&self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
            callback(fs::remove_dir_all(path).is_ok());
        }
    }

    /// The entries of a directory listing, for `enumerate_files`.
    struct Listing {
        paths: Vec<PathBuf>,
        /// The directory could not be read.
        has_error: bool,
    }

    impl SimpleFileEnumerator for Listing {
        fn next(&mut self) -> Option<FileEnumerationEntry> {
            let path = self.paths.pop()?;
            let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            Some(FileEnumerationEntry::new(
                path,
                i64::try_from(size).unwrap_or(i64::MAX),
                Default::default(),
                Default::default(),
            ))
        }

        fn has_error(&self) -> bool {
            self.has_error
        }
    }

    /// A file in the temporary directory, removed on drop.
    struct TempFile(PathBuf);

    impl TempFile {
        /// Creates a zeroed file of `size` bytes with a name no other test uses.
        fn create(size: u64) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "net-disk-cache-s3-storage-block-{}-{}",
                std::process::id(),
                n
            ));
            let file = fs::File::create(&path);
            let Ok(file) = file else {
                panic!("the test file should be created");
            };
            let _ = file.set_len(size);
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    /// Opens a block file of the tests, mapped to 8192 bytes, as `MappedFile`.
    fn open_mapped(temp: &TempFile) -> Rc<RefCell<MappedFile>> {
        let mut file = MappedFile::new();
        assert!(file.init(&OsFileSystem, &temp.0, 8192));
        Rc::new(RefCell::new(file))
    }

    fn block(file: &Rc<RefCell<MappedFile>>, address: u32) -> StorageBlock<EntryStore> {
        let mut addr = Addr::new();
        addr.set_value(address);
        StorageBlock::new(Some(file.clone()), addr)
    }

    #[test]
    fn storage_block_load_store() {
        let temp = TempFile::create(4 * 1024 * 1024);
        let file = open_mapped(&temp);
        let mut entry1 = block(&file, 0xa001_0001);
        *entry1.data() = EntryStore::default();
        entry1.data().hash = 0xaa5555aa;
        entry1.data().rankings_node = 0xa0010002;
        assert!(entry1.store());
        entry1.data().hash = 0x88118811;
        entry1.data().rankings_node = 0xa0040009;
        assert!(entry1.load());
        assert_eq!(0xaa5555aa, entry1.data().hash);
        assert_eq!(0xa0010002, entry1.data().rankings_node);
    }

    #[test]
    fn storage_block_set_data() {
        let temp = TempFile::create(4 * 1024 * 1024);
        let file = open_mapped(&temp);
        let mut entry1 = block(&file, 0xa001_0001);
        entry1.data().hash = 0xaa5555aa;
        let mut entry2 = block(&file, 0xa001_0002);
        assert!(entry2.load());
        assert_eq!(0, entry2.data().hash);
        assert!(!Rc::ptr_eq(
            &entry1.all_data().unwrap_or_default(),
            &entry2.all_data().unwrap_or_default()
        ));
        entry2.set_data(entry1.all_data());
        assert_eq!(0xaa5555aa, entry2.data().hash);
        assert!(Rc::ptr_eq(
            &entry1.all_data().unwrap_or_default(),
            &entry2.all_data().unwrap_or_default()
        ));
    }

    #[test]
    fn storage_block_set_data_empty_has_no_data() {
        let temp = TempFile::create(4 * 1024 * 1024);
        let file = open_mapped(&temp);
        let mut entry = block(&file, 0xa001_0001);
        let empty: SharedData<EntryStore> = Rc::new(RefCell::new(Vec::new()));
        entry.set_data(Some(empty));
        // An empty span is no data, so the data is allocated on the next use.
        assert!(!entry.has_data());
        assert!(!entry.own_data());
        entry.data().hash = 7;
        assert!(entry.has_data());
        assert!(entry.own_data());
        assert_eq!(7, entry.data().hash);
    }

    #[test]
    fn storage_block_set_modified() {
        let temp = TempFile::create(4 * 1024 * 1024);
        let file = open_mapped(&temp);
        let mut entry1 = block(&file, 0xa001_0003);
        assert!(entry1.load());
        assert_eq!(0, entry1.data().hash);
        entry1.data().hash = 0x45687912;
        entry1.set_modified();
        drop(entry1);
        let mut entry2 = block(&file, 0xa001_0003);
        assert!(entry2.load());
        assert_eq!(0x45687912, entry2.data().hash);
    }

    #[test]
    fn storage_block_different_num_buffers() {
        let temp = TempFile::create(4 * 1024 * 1024);
        let file = open_mapped(&temp);
        // Two buffers at index 1.
        let mut entry1 = block(&file, 0xa101_0001);
        assert!(entry1.load());
        // One buffer at index 3.
        let mut entry2 = block(&file, 0xa001_0003);
        assert!(entry2.load());
        // Now two buffers at index 1.
        entry2.copy_from(&mut entry1);
        assert!(entry2.load());
    }

    #[test]
    fn storage_block_copy_from() {
        let temp = TempFile::create(4 * 1024 * 1024);
        let file = open_mapped(&temp);
        // One buffer at index 1.
        let mut entry1 = block(&file, 0xa001_0001);
        assert!(entry1.load());
        entry1.data().creation_time = 1;
        assert!(entry1.store());
        // One buffer at index 3.
        let mut entry2 = block(&file, 0xa001_0003);
        assert!(entry2.load());
        entry2.data().creation_time = 3;
        assert!(entry2.store());
        // `entry2` points to the same block as `entry1` after the copy, both
        // with and without loading it from disk again.
        entry2.copy_from(&mut entry1);
        assert_eq!(entry1.address(), entry2.address());
        assert_eq!(1, entry2.data().creation_time);
        let self_hash1 = entry1.data().self_hash;
        assert_eq!(self_hash1, entry2.data().self_hash);
        assert!(entry2.load());
        assert_eq!(1, entry2.data().creation_time);
        assert_eq!(self_hash1, entry2.data().self_hash);
    }
}
