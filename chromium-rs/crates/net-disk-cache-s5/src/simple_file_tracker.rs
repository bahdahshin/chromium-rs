// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_file_tracker.h` and `.cc`.
//!
//! The tracker lends out the files of simple cache entries and closes the
//! least recently used ones when more than `file_limit` files are open.
//!
//! The C++ class is shared between threads and uses a lock. Here the state is
//! in a `RefCell`, and the files are in `Rc`s, because [`CacheFile`] has no
//! `Send` bound. A tracker therefore belongs to one thread.
//!
//! The owner of a file is identified by the address of the
//! [`SimpleSynchronousEntry`], as in C++. The owner must not move while it is
//! registered.

use std::cell::{RefCell, RefMut};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use net_disk_cache_s2::simple_entry_format::SIMPLE_ENTRY_TOTAL_FILE_COUNT;
use net_disk_cache_s2::simple_histogram_enums::FileDescriptorLimiterOp;
use net_http_s4::cache_file::CacheFile;
use net_http_s4::disk_cache::BackendFileOperations;

/// The default `file_limit`: half of what the smallest supported OS allows.
pub const DEFAULT_FILE_LIMIT: i32 = 512;

/// `kSimpleEntryTotalFileCount`.
const TOTAL_FILE_COUNT: usize = SIMPLE_ENTRY_TOTAL_FILE_COUNT as usize;

/// The name of the histogram of the file descriptor limiter.
const FILE_DESCRIPTOR_LIMITER_ACTION: &str = "SimpleCache.FileDescriptorLimiterAction";

// The `base::File::Flags` that the tracker passes to `OpenFile`.
const FLAG_OPEN: u32 = 1 << 0;
const FLAG_READ: u32 = 1 << 5;
const FLAG_WRITE: u32 = 1 << 6;
const FLAG_WIN_SHARE_DELETE: u32 = 1 << 15;

/// The entry that owns a registered file. Stands in for the
/// `SimpleSynchronousEntry` of the C++ code, whose implementation is not
/// ported. The tracker needs only these two methods from it.
pub trait SimpleSynchronousEntry {
    /// `entry_file_key()`: the current key of the entry.
    fn entry_file_key(&self) -> EntryFileKey;

    /// `GetFilenameForSubfile`: the path of the file for `subfile`.
    fn get_filename_for_subfile(&self, subfile: SubFile) -> PathBuf;
}

/// `SimpleFileTracker::SubFile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubFile {
    File0,
    File1,
    FileSparse,
}

impl SubFile {
    /// The index of the file in the per-entry arrays (`static_cast<int>`).
    fn index(self) -> usize {
        match self {
            SubFile::File0 => 0,
            SubFile::File1 => 1,
            SubFile::FileSparse => 2,
        }
    }
}

/// `SimpleFileTracker::EntryFileKey`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntryFileKey {
    pub entry_hash: u64,
    /// 0 means an active, not doomed entry. Other values give distinct file
    /// names to entries that were doomed.
    pub doom_generation: u64,
}

impl EntryFileKey {
    /// `EntryFileKey(uint64_t hash)`.
    pub fn new(entry_hash: u64) -> Self {
        Self {
            entry_hash,
            doom_generation: 0,
        }
    }
}

/// The state of one file of an entry: `TrackedFiles::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    NoRegistration,
    Registered,
    Acquired,
    AcquiredPendingClose,
}

/// A file that the tracker has open.
struct OpenFile {
    /// `IsValid()` of the file. A file does not become invalid while it is
    /// open, so [`FileHandle::is_ok`] reads this, and does not borrow the file.
    /// A `get` guard may be holding the file.
    valid: bool,
    file: RefCell<Box<dyn CacheFile>>,
}

impl OpenFile {
    fn new(file: Box<dyn CacheFile>) -> Self {
        Self {
            valid: file.is_valid(),
            file: RefCell::new(file),
        }
    }
}

/// An open file, shared with the handles that borrow it.
type SharedCacheFile = Rc<OpenFile>;

/// `SimpleFileTracker::TrackedFiles`: the files of one owner.
struct TrackedFiles {
    /// The address of the owner. Used only as a key.
    owner_id: usize,
    key: EntryFileKey,
    files: [Option<SharedCacheFile>; TOTAL_FILE_COUNT],
    state: [State; TOTAL_FILE_COUNT],
}

impl TrackedFiles {
    fn new(owner_id: usize, key: EntryFileKey) -> Self {
        Self {
            owner_id,
            key,
            files: std::array::from_fn(|_| None),
            state: [State::NoRegistration; TOTAL_FILE_COUNT],
        }
    }

    /// `Empty`: true if no file of this owner is registered.
    fn is_empty(&self) -> bool {
        self.state.iter().all(|&s| s == State::NoRegistration)
    }

    /// `HasOpenFiles`: true if a file is open, even if it is not registered.
    fn has_open_files(&self) -> bool {
        self.files.iter().any(Option::is_some)
    }
}

/// The lock-protected state of the tracker.
struct Inner {
    /// Files by entry hash. Entries with the same hash are kept in a list.
    tracked_files: HashMap<u64, Vec<TrackedFiles>>,
    /// The owners with open files, as `(entry hash, owner id)`. The front is
    /// the most recently used.
    lru: VecDeque<(u64, usize)>,
    file_limit: i32,
    /// The number of files that are open. A file that is closing is not
    /// counted.
    open_files: i32,
    histograms: Histograms,
}

impl Inner {
    /// `Find`: the entry of `owner_id`, which must be registered.
    ///
    /// # Panics
    ///
    /// Panics if no file of the hash is tracked, or the owner is not tracked
    /// under it. The C++ `CHECK` and `LOG(DFATAL)` stop the program in the
    /// same cases.
    fn find_mut(&mut self, hash: u64, owner_id: usize) -> &mut TrackedFiles {
        let Some(candidates) = self.tracked_files.get_mut(&hash) else {
            panic!("SimpleFileTracker operation on a hash that is not tracked");
        };
        let Some(index) = candidates.iter().position(|c| c.owner_id == owner_id) else {
            panic!("SimpleFileTracker operation on non-found entry");
        };
        &mut candidates[index]
    }

    /// Finds an entry without the panics of `find_mut`.
    fn node_mut(&mut self, hash: u64, owner_id: usize) -> Option<&mut TrackedFiles> {
        self.tracked_files
            .get_mut(&hash)?
            .iter_mut()
            .find(|c| c.owner_id == owner_id)
    }

    fn record(&self, op: FileDescriptorLimiterOp) {
        self.histograms
            .record(FILE_DESCRIPTOR_LIMITER_ACTION, op as i64);
    }

    /// `EnsureInFrontOfLRU`: marks the owner as the most recently used.
    fn ensure_in_front_of_lru(&mut self, hash: u64, owner_id: usize) {
        let id = (hash, owner_id);
        if self.lru.front() == Some(&id) {
            return;
        }
        self.remove_from_lru(id);
        self.lru.push_front(id);
    }

    /// `InLRUList`: true if the owner is in the LRU list.
    fn in_lru(&self, hash: u64, owner_id: usize) -> bool {
        self.lru.contains(&(hash, owner_id))
    }

    /// `RemoveIfLinked`: removes the owner from the LRU list, if it is there.
    fn remove_from_lru(&mut self, id: (u64, usize)) {
        if self.in_lru(id.0, id.1) {
            if let Some(position) = self.lru.iter().position(|&x| x == id) {
                self.lru.remove(position);
            }
        }
    }

    /// `PrepareClose`: takes out the file at `index`, and forgets the owner if
    /// it has no files left.
    fn prepare_close(
        &mut self,
        hash: u64,
        owner_id: usize,
        index: usize,
    ) -> Option<SharedCacheFile> {
        let node = self.find_mut(hash, owner_id);
        let file_out = node.files[index].take();
        node.state[index] = State::NoRegistration;
        if node.is_empty() {
            if let Some(candidates) = self.tracked_files.get_mut(&hash) {
                candidates.retain(|c| c.owner_id != owner_id);
                if candidates.is_empty() {
                    self.tracked_files.remove(&hash);
                }
            }
            self.remove_from_lru((hash, owner_id));
        }
        if file_out.is_some() {
            self.open_files -= 1;
        }
        file_out
    }

    /// `CloseFilesIfTooManyOpen`: while too many files are open, moves the
    /// registered files of the least recently used owners to `files_to_close`.
    fn close_files_if_too_many_open(&mut self, files_to_close: &mut Vec<SharedCacheFile>) {
        // Walk from the least recently used (the back) to the front. Removing
        // the entry at `index` leaves the entries before it at the same index.
        let mut index = self.lru.len();
        while self.open_files > self.file_limit && index > 0 {
            index -= 1;
            let Some(&(hash, owner_id)) = self.lru.get(index) else {
                continue;
            };
            let Some(node) = self.node_mut(hash, owner_id) else {
                self.lru.remove(index);
                continue;
            };
            // Close the registered subfiles of this owner.
            let mut closed = 0;
            for j in 0..TOTAL_FILE_COUNT {
                if node.state[j] == State::Registered {
                    if let Some(file) = node.files[j].take() {
                        files_to_close.push(file);
                        closed += 1;
                    }
                }
            }
            let has_open = node.has_open_files();
            self.open_files -= closed;
            for _ in 0..closed {
                self.record(FileDescriptorLimiterOp::CloseFile);
            }
            if !has_open {
                // Nothing here can be closed, so take the owner out of the LRU
                // for now. It is put back when its files are reopened.
                self.lru.remove(index);
            }
        }
    }

    /// `ReopenFile`: opens the file of `subfile` again, if it is not open.
    fn reopen_file(
        &mut self,
        file_operations: &mut dyn BackendFileOperations,
        hash: u64,
        owner_id: usize,
        owner: &dyn SimpleSynchronousEntry,
        subfile: SubFile,
    ) {
        let index = subfile.index();
        let flags = FLAG_OPEN | FLAG_READ | FLAG_WRITE | FLAG_WIN_SHARE_DELETE;
        let file_path = owner.get_filename_for_subfile(subfile);
        let file = file_operations.open_file(&file_path, flags);
        let valid = file.is_valid();
        let node = self.find_mut(hash, owner_id);
        if valid {
            node.files[index] = Some(Rc::new(OpenFile::new(file)));
            self.open_files += 1;
            self.record(FileDescriptorLimiterOp::ReopenFile);
        } else {
            node.files[index] = None;
            self.record(FileDescriptorLimiterOp::FailReopenFile);
        }
    }
}

/// `SimpleFileTracker`.
pub struct SimpleFileTracker {
    inner: RefCell<Inner>,
}

impl Default for SimpleFileTracker {
    fn default() -> Self {
        Self::new(DEFAULT_FILE_LIMIT)
    }
}

impl SimpleFileTracker {
    /// `SimpleFileTracker(int file_limit)`. The histograms are kept in a new
    /// [`Histograms`].
    pub fn new(file_limit: i32) -> Self {
        Self::with_histograms(file_limit, Histograms::default())
    }

    /// Like [`SimpleFileTracker::new`], but the samples of the file descriptor
    /// limiter go to `histograms`, so a test can read them.
    pub fn with_histograms(file_limit: i32, histograms: Histograms) -> Self {
        Self {
            inner: RefCell::new(Inner {
                tracked_files: HashMap::new(),
                lru: VecDeque::new(),
                file_limit,
                open_files: 0,
                histograms,
            }),
        }
    }

    /// `Register`: records `file` as the file for `subfile` of `owner`. The
    /// owner must be closed again with [`SimpleFileTracker::close`] before it
    /// is dropped. `file` must be valid.
    pub fn register(
        &self,
        owner: &dyn SimpleSynchronousEntry,
        subfile: SubFile,
        file: Box<dyn CacheFile>,
    ) {
        debug_assert!(file.is_valid());
        let key = owner.entry_file_key();
        let hash = key.entry_hash;
        let owner_id = owner_id(owner);
        let index = subfile.index();
        let mut files_to_close = Vec::new();
        {
            let mut inner = self.inner.borrow_mut();
            let candidates = inner.tracked_files.entry(hash).or_default();
            if !candidates.iter().any(|c| c.owner_id == owner_id) {
                candidates.push(TrackedFiles::new(owner_id, key));
            }
            inner.ensure_in_front_of_lru(hash, owner_id);
            let node = inner.find_mut(hash, owner_id);
            debug_assert_eq!(State::NoRegistration, node.state[index]);
            node.files[index] = Some(Rc::new(OpenFile::new(file)));
            node.state[index] = State::Registered;
            inner.open_files += 1;
            inner.close_files_if_too_many_open(&mut files_to_close);
        }
        drop(files_to_close);
    }

    /// `Acquire`: lends out the file of `subfile` for `owner`. The file stays
    /// open until the handle is dropped. Check [`FileHandle::is_ok`] before
    /// using it, since the file may have been closed and reopened, and the
    /// reopen may have failed.
    ///
    /// # Panics
    ///
    /// Panics if `owner` is not registered (see `Inner::find_mut`).
    pub fn acquire(
        &self,
        file_operations: &mut dyn BackendFileOperations,
        owner: &dyn SimpleSynchronousEntry,
        subfile: SubFile,
    ) -> FileHandle<'_> {
        let key = owner.entry_file_key();
        let hash = key.entry_hash;
        let owner_id = owner_id(owner);
        let index = subfile.index();
        let mut files_to_close = Vec::new();
        let file = {
            let mut inner = self.inner.borrow_mut();
            let node = inner.find_mut(hash, owner_id);
            debug_assert_eq!(State::Registered, node.state[index]);
            node.state[index] = State::Acquired;
            inner.ensure_in_front_of_lru(hash, owner_id);

            // Reopening may go over the limit. The files of this owner are
            // acquired, so they are not closed.
            let needs_reopen = inner.find_mut(hash, owner_id).files[index].is_none();
            if needs_reopen {
                inner.reopen_file(file_operations, hash, owner_id, owner, subfile);
                inner.close_files_if_too_many_open(&mut files_to_close);
            }
            inner.find_mut(hash, owner_id).files[index].clone()
        };
        drop(files_to_close);
        FileHandle::new(self, owner_id, hash, subfile, file)
    }

    /// `Release`: the handle of `subfile` is dropped.
    fn release(&self, owner_id: usize, hash: u64, subfile: SubFile) {
        let index = subfile.index();
        let mut files_to_close = Vec::new();
        {
            let mut inner = self.inner.borrow_mut();
            let node = inner.find_mut(hash, owner_id);
            debug_assert!(
                node.state[index] == State::Acquired
                    || node.state[index] == State::AcquiredPendingClose
            );
            if node.state[index] == State::AcquiredPendingClose {
                // A close was deferred until now.
                if let Some(file) = inner.prepare_close(hash, owner_id, index) {
                    files_to_close.push(file);
                }
            } else {
                node.state[index] = State::Registered;
            }
            // Maybe too many files are open now. Earlier, everything may have
            // been lent out.
            inner.close_files_if_too_many_open(&mut files_to_close);
        }
        drop(files_to_close);
    }

    /// `Close`: the owner will not use `subfile` again, so the file can be
    /// closed. If the file is lent out, it is closed when it is returned.
    ///
    /// # Panics
    ///
    /// Panics if `owner` is not registered (see `Inner::find_mut`).
    pub fn close(&self, owner: &dyn SimpleSynchronousEntry, subfile: SubFile) {
        let key = owner.entry_file_key();
        let hash = key.entry_hash;
        let owner_id = owner_id(owner);
        let index = subfile.index();
        let _file_to_close = {
            let mut inner = self.inner.borrow_mut();
            let node = inner.find_mut(hash, owner_id);
            debug_assert!(
                node.state[index] == State::Acquired || node.state[index] == State::Registered
            );
            if node.state[index] == State::Acquired {
                // The file is lent out. Delay the close until it is released,
                // even if this is the last close.
                node.state[index] = State::AcquiredPendingClose;
                None
            } else {
                inner.prepare_close(hash, owner_id, index)
            }
        };
    }

    /// `Doom`: gives `key` a doom generation that no other entry with the same
    /// hash has. The caller uses it to name the files. The entries of
    /// `owner` that the tracker knows are updated too.
    ///
    /// # Panics
    ///
    /// Panics if no entry of the hash of `key` is tracked, or if the doom
    /// generation would wrap around.
    pub fn doom(&self, owner: &dyn SimpleSynchronousEntry, key: &mut EntryFileKey) {
        let owner_id = owner_id(owner);
        let mut inner = self.inner.borrow_mut();
        let Some(candidates) = inner.tracked_files.get_mut(&key.entry_hash) else {
            panic!("SimpleFileTracker::Doom on a hash that is not tracked");
        };
        let max_doom_gen = candidates
            .iter()
            .map(|c| c.key.doom_generation)
            .fold(0, u64::max);
        // It would take more than 500 years to doom the same hash enough times
        // to wrap the 64 bit counter. If it did wrap, two keys could be mixed up.
        assert_ne!(max_doom_gen, u64::MAX, "doom generation would wrap around");
        let new_doom_gen = max_doom_gen + 1;

        // Update the external key.
        key.doom_generation = new_doom_gen;

        // Update our own.
        for candidate in candidates.iter_mut() {
            if candidate.owner_id == owner_id {
                candidate.key.doom_generation = new_doom_gen;
            }
        }
    }

    /// `IsEmptyForTesting`: true if no state is kept.
    pub fn is_empty_for_testing(&self) -> bool {
        let inner = self.inner.borrow();
        inner.tracked_files.is_empty() && inner.lru.is_empty()
    }
}

impl Drop for SimpleFileTracker {
    fn drop(&mut self) {
        let inner = self.inner.get_mut();
        debug_assert!(inner.lru.is_empty());
        debug_assert!(inner.tracked_files.is_empty());
    }
}

/// The identity of an owner: its address, as in the C++ code.
fn owner_id(owner: &dyn SimpleSynchronousEntry) -> usize {
    std::ptr::from_ref(owner).cast::<()>() as usize
}

/// `SimpleFileTracker::FileHandle`: a lent-out file. While it is alive, the
/// file is not closed. Dropping it releases the file.
pub struct FileHandle<'a> {
    /// Set for a handle from [`SimpleFileTracker::acquire`]. A default handle
    /// has none, and releases nothing.
    tracker: Option<&'a SimpleFileTracker>,
    owner_id: usize,
    hash: u64,
    subfile: SubFile,
    /// `None` if the file could not be opened again.
    file: Option<SharedCacheFile>,
}

impl Default for FileHandle<'_> {
    fn default() -> Self {
        Self {
            tracker: None,
            owner_id: 0,
            hash: 0,
            subfile: SubFile::File0,
            file: None,
        }
    }
}

impl<'a> FileHandle<'a> {
    /// The `FileHandle(file_tracker, entry, subfile, file)` constructor.
    fn new(
        tracker: &'a SimpleFileTracker,
        owner_id: usize,
        hash: u64,
        subfile: SubFile,
        file: Option<SharedCacheFile>,
    ) -> Self {
        Self {
            tracker: Some(tracker),
            owner_id,
            hash,
            subfile,
            file,
        }
    }

    /// `IsOK`: true if the handle has a file that is valid.
    pub fn is_ok(&self) -> bool {
        self.file.as_ref().is_some_and(|file| file.valid)
    }

    /// `get` and `operator->`: the file. `None` if there is none. The file
    /// is borrowed while the guard lives.
    pub fn get(&self) -> Option<RefMut<'_, Box<dyn CacheFile>>> {
        self.file.as_ref().map(|file| file.file.borrow_mut())
    }
}

impl Drop for FileHandle<'_> {
    fn drop(&mut self) {
        // Drop the file first. It is still open, as the tracker keeps the
        // other reference.
        self.file = None;
        if let Some(tracker) = self.tracker.take() {
            tracker.release(self.owner_id, self.hash, self.subfile);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::fs::{self, File, OpenOptions};
    use std::os::unix::fs::FileExt;

    use net_http_s4::disk_cache::{
        DeleteFileMode, FileEnumerationEntry, FileEnumerator, FileError, FileInfo,
        UnboundBackendFileOperations,
    };
    use net_http_s4::external::SequencedTaskRunner;

    use std::path::Path;

    use crate::simple_file_enumerator::SimpleFileEnumerator;
    use crate::simple_util::{
        get_filename_from_entry_file_key_and_file_index, get_sparse_filename_from_entry_file_key,
    };

    /// A `CacheFile` on a real file, as `BasicCacheFile` is in C++.
    struct TestCacheFile {
        file: Option<File>,
    }

    impl CacheFile for TestCacheFile {
        fn is_valid(&self) -> bool {
            self.file.is_some()
        }

        fn error_details(&self) -> FileError {
            FileError(0)
        }

        fn read(&mut self, offset: i64, data: &mut [u8]) -> Option<usize> {
            self.file.as_ref()?.read_at(data, offset as u64).ok()
        }

        fn write(&mut self, offset: i64, data: &[u8]) -> Option<usize> {
            self.file.as_ref()?.write_at(data, offset as u64).ok()
        }

        fn get_info(&mut self, file_info: &mut FileInfo) -> bool {
            let Some(file) = self.file.as_ref() else {
                return false;
            };
            let Ok(metadata) = file.metadata() else {
                return false;
            };
            file_info.size = i64::try_from(metadata.len()).unwrap_or(i64::MAX);
            file_info.is_directory = metadata.is_dir();
            true
        }

        fn get_length(&mut self) -> i64 {
            self.file
                .as_ref()
                .and_then(|f| f.metadata().ok())
                .and_then(|m| i64::try_from(m.len()).ok())
                .unwrap_or(-1)
        }

        fn set_length(&mut self, length: i64) -> bool {
            let Ok(length) = u64::try_from(length) else {
                return false;
            };
            self.file
                .as_ref()
                .is_some_and(|f| f.set_len(length).is_ok())
        }

        fn read_and_check(&mut self, offset: i64, data: &mut [u8]) -> bool {
            self.file
                .as_ref()
                .is_some_and(|f| f.read_exact_at(data, offset as u64).is_ok())
        }

        fn write_and_check(&mut self, offset: i64, data: &[u8]) -> bool {
            self.file
                .as_ref()
                .is_some_and(|f| f.write_all_at(data, offset as u64).is_ok())
        }
    }

    /// `FileEnumerator` over a [`SimpleFileEnumerator`].
    struct DirEnumerator(SimpleFileEnumerator);

    impl FileEnumerator for DirEnumerator {
        fn next(&mut self) -> Option<FileEnumerationEntry> {
            self.0.next()
        }

        fn has_error(&self) -> bool {
            self.0.has_error()
        }
    }

    /// The unbound form of [`TrivialFileOperations`]. It has no thread to bind to.
    struct UnboundTrivial;

    impl UnboundBackendFileOperations for UnboundTrivial {
        fn bind(
            &mut self,
            _task_runner: Rc<dyn SequencedTaskRunner>,
        ) -> Box<dyn BackendFileOperations> {
            Box::new(TrivialFileOperations)
        }
    }

    /// `TrivialFileOperations`, on the file system. Its callbacks run before
    /// the call returns, which is not how the C++ runs them.
    struct TrivialFileOperations;

    impl BackendFileOperations for TrivialFileOperations {
        fn create_directory(&mut self, path: &Path) -> bool {
            fs::create_dir_all(path).is_ok()
        }

        fn path_exists(&mut self, path: &Path) -> bool {
            path.exists()
        }

        fn directory_exists(&mut self, path: &Path) -> bool {
            path.is_dir()
        }

        fn open_file(&mut self, path: &Path, flags: u32) -> Box<dyn CacheFile> {
            let mut options = OpenOptions::new();
            options.read(flags & FLAG_READ != 0);
            options.write(flags & FLAG_WRITE != 0);
            let file = options.open(path).ok();
            Box::new(TestCacheFile { file })
        }

        fn delete_file(&mut self, path: &Path, _mode: DeleteFileMode) -> bool {
            fs::remove_file(path).is_ok()
        }

        fn replace_file(
            &mut self,
            from_path: &Path,
            to_path: &Path,
            error: &mut FileError,
        ) -> bool {
            let ok = fs::rename(from_path, to_path).is_ok();
            if !ok {
                *error = FileError(-1);
            }
            ok
        }

        fn get_file_info(&mut self, path: &Path) -> Option<FileInfo> {
            let metadata = fs::metadata(path).ok()?;
            Some(FileInfo {
                size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
                is_directory: metadata.is_dir(),
                ..FileInfo::default()
            })
        }

        fn enumerate_files(&mut self, path: &Path) -> Box<dyn FileEnumerator> {
            Box::new(DirEnumerator(SimpleFileEnumerator::new(path)))
        }

        fn cleanup_directory(&mut self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
            let mut ok = true;
            if let Ok(entries) = fs::read_dir(path) {
                for entry in entries.flatten() {
                    ok &= fs::remove_file(entry.path()).is_ok();
                }
            }
            callback(ok);
        }

        fn unbind(&mut self) -> Box<dyn UnboundBackendFileOperations> {
            Box::new(UnboundTrivial)
        }

        fn is_encrypted(&self) -> bool {
            false
        }
    }

    /// Stands in for `SimpleSynchronousEntry`, whose implementation is not
    /// ported. It has the key and the directory, and names its files as the
    /// C++ does.
    struct FakeEntry {
        dir: PathBuf,
        key: Cell<EntryFileKey>,
    }

    impl FakeEntry {
        fn new(dir: &Path, hash: u64) -> Self {
            Self {
                dir: dir.to_path_buf(),
                key: Cell::new(EntryFileKey::new(hash)),
            }
        }
    }

    impl SimpleSynchronousEntry for FakeEntry {
        fn entry_file_key(&self) -> EntryFileKey {
            self.key.get()
        }

        fn get_filename_for_subfile(&self, subfile: SubFile) -> PathBuf {
            let key = self.key.get();
            let name = match subfile {
                SubFile::FileSparse => get_sparse_filename_from_entry_file_key(&key),
                other => {
                    get_filename_from_entry_file_key_and_file_index(&key, other.index() as i32)
                }
            };
            self.dir.join(name)
        }
    }

    /// A new, empty directory for one test.
    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "net-disk-cache-s5-tracker-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create test directory");
        dir
    }

    /// Creates a file, which must not exist, and wraps it. The file is only
    /// writable, as in the C++ tests, unless `read` is true.
    fn create_file(path: &Path, read: bool) -> Box<dyn CacheFile> {
        let file = OpenOptions::new()
            .create_new(true)
            .read(read)
            .write(true)
            .open(path)
            .expect("create test file");
        Box::new(TestCacheFile { file: Some(file) })
    }

    #[test]
    fn basic() {
        let dir = test_dir("basic");
        let entry = FakeEntry::new(&dir, 1);
        let mut ops = TrivialFileOperations;
        let tracker = SimpleFileTracker::new(4);

        // Pass some files to the tracker, and do I/O on them afterwards.
        let path_0 = dir.join("file_0");
        let path_1 = dir.join("file_1");
        tracker.register(&entry, SubFile::File0, create_file(&path_0, false));
        tracker.register(&entry, SubFile::File1, create_file(&path_1, false));

        let msg_0 = b"Hello";
        let msg_1 = b"Worldish Place";
        {
            let borrow_0 = tracker.acquire(&mut ops, &entry, SubFile::File0);
            let borrow_1 = tracker.acquire(&mut ops, &entry, SubFile::File1);
            assert_eq!(
                Some(msg_0.len()),
                borrow_0.get().and_then(|mut f| f.write(0, msg_0))
            );
            assert_eq!(
                Some(msg_1.len()),
                borrow_1.get().and_then(|mut f| f.write(0, msg_1))
            );

            // File 0 is released and closed later. File 1 is closed first.
            tracker.close(&entry, SubFile::File1);
        }
        tracker.close(&entry, SubFile::File0);

        assert_eq!(msg_0.to_vec(), fs::read(&path_0).expect("read file 0"));
        assert_eq!(msg_1.to_vec(), fs::read(&path_1).expect("read file 1"));
        assert!(tracker.is_empty_for_testing());
    }

    #[test]
    fn collision() {
        // Two entries with the same hash.
        let dir = test_dir("collision");
        let entry = FakeEntry::new(&dir, 1);
        let entry2 = FakeEntry::new(&dir, 1);
        let mut ops = TrivialFileOperations;
        let tracker = SimpleFileTracker::new(4);

        let path = dir.join("file");
        let path2 = dir.join("file2");
        tracker.register(&entry, SubFile::File0, create_file(&path, false));
        tracker.register(&entry2, SubFile::File0, create_file(&path2, false));

        let msg = b"Alpha";
        let msg2 = b"Beta";
        {
            let borrow = tracker.acquire(&mut ops, &entry, SubFile::File0);
            let borrow2 = tracker.acquire(&mut ops, &entry2, SubFile::File0);
            assert_eq!(
                Some(msg.len()),
                borrow.get().and_then(|mut f| f.write(0, msg))
            );
            assert_eq!(
                Some(msg2.len()),
                borrow2.get().and_then(|mut f| f.write(0, msg2))
            );
        }
        tracker.close(&entry, SubFile::File0);
        tracker.close(&entry2, SubFile::File0);

        assert_eq!(msg.to_vec(), fs::read(&path).expect("read file"));
        assert_eq!(msg2.to_vec(), fs::read(&path2).expect("read file 2"));
        assert!(tracker.is_empty_for_testing());
    }

    #[test]
    fn reopen() {
        // An entry may go from Register to Close to Register again.
        let dir = test_dir("reopen");
        let entry = FakeEntry::new(&dir, 1);
        let tracker = SimpleFileTracker::new(4);

        let path_0 = dir.join("file_0");
        let path_1 = dir.join("file_1");
        tracker.register(&entry, SubFile::File0, create_file(&path_0, false));
        tracker.register(&entry, SubFile::File1, create_file(&path_1, false));

        tracker.close(&entry, SubFile::File1);
        let file_1b = OpenOptions::new()
            .write(true)
            .open(&path_1)
            .expect("reopen file 1");
        tracker.register(
            &entry,
            SubFile::File1,
            Box::new(TestCacheFile {
                file: Some(file_1b),
            }),
        );
        tracker.close(&entry, SubFile::File0);
        tracker.close(&entry, SubFile::File1);
        assert!(tracker.is_empty_for_testing());
    }

    #[test]
    fn pointer_stability() {
        // A handle stays valid while other files are registered, and the
        // least recently used ones are closed.
        let dir = test_dir("pointer-stability");
        let tracker = SimpleFileTracker::new(4);
        let entries: Vec<FakeEntry> = (0..8).map(|_| FakeEntry::new(&dir, 1)).collect();
        let mut ops = TrivialFileOperations;

        tracker.register(
            &entries[0],
            SubFile::File0,
            create_file(&dir.join("0"), false),
        );
        let msg = b"Message to write";
        {
            let borrow = tracker.acquire(&mut ops, &entries[0], SubFile::File0);
            for (i, entry) in entries.iter().enumerate().skip(1) {
                tracker.register(
                    entry,
                    SubFile::File0,
                    create_file(&dir.join(i.to_string()), false),
                );
            }
            assert_eq!(
                Some(msg.len()),
                borrow.get().and_then(|mut f| f.write(0, msg))
            );
        }

        for entry in &entries {
            tracker.close(entry, SubFile::File0);
        }

        assert_eq!(msg.to_vec(), fs::read(dir.join("0")).expect("read file 0"));
        assert!(tracker.is_empty_for_testing());
    }

    #[test]
    fn doom() {
        let dir = test_dir("doom");
        let tracker = SimpleFileTracker::new(4);
        let entry1 = FakeEntry::new(&dir, 1);
        tracker.register(
            &entry1,
            SubFile::File0,
            create_file(&dir.join("file1"), false),
        );
        let mut key1 = entry1.entry_file_key();
        tracker.doom(&entry1, &mut key1);
        assert_ne!(0, key1.doom_generation);

        // Another entry with the same hash.
        let entry2 = FakeEntry::new(&dir, 1);
        tracker.register(
            &entry2,
            SubFile::File0,
            create_file(&dir.join("file2"), false),
        );
        let mut key2 = entry2.entry_file_key();
        tracker.doom(&entry2, &mut key2);
        assert_ne!(0, key2.doom_generation);
        assert_ne!(key1.doom_generation, key2.doom_generation);

        tracker.close(&entry1, SubFile::File0);
        tracker.close(&entry2, SubFile::File0);
    }

    #[test]
    fn over_limit() {
        let dir = test_dir("over-limit");
        let histograms = Histograms::default();
        const FILE_LIMIT: i32 = 4;
        let tracker = SimpleFileTracker::with_histograms(FILE_LIMIT, histograms.clone());
        let mut ops = TrivialFileOperations;
        let count = |op: FileDescriptorLimiterOp| {
            histograms.count(FILE_DESCRIPTOR_LIMITER_ACTION, op as i64)
        };

        // More entries than the limit.
        const ENTRIES: usize = 10;
        let entries: Vec<FakeEntry> = (0..ENTRIES)
            .map(|i| FakeEntry::new(&dir, i as u64))
            .collect();
        let mut names = Vec::new();
        for entry in &entries {
            let name = entry.get_filename_for_subfile(SubFile::File0);
            tracker.register(entry, SubFile::File0, create_file(&name, true));
            names.push(name);
        }

        assert_eq!(
            ENTRIES - FILE_LIMIT as usize,
            count(FileDescriptorLimiterOp::CloseFile)
        );
        assert_eq!(0, count(FileDescriptorLimiterOp::ReopenFile));
        assert_eq!(0, count(FileDescriptorLimiterOp::FailReopenFile));

        // Hold on to the last one. It is open until the end of the test.
        let borrow_last = tracker.acquire(&mut ops, &entries[ENTRIES - 1], SubFile::File0);
        assert_eq!(
            Some(1),
            borrow_last.get().and_then(|mut f| f.write(0, b"L"))
        );

        assert_eq!(
            ENTRIES - FILE_LIMIT as usize,
            count(FileDescriptorLimiterOp::CloseFile)
        );
        assert_eq!(0, count(FileDescriptorLimiterOp::ReopenFile));
        assert_eq!(0, count(FileDescriptorLimiterOp::FailReopenFile));

        // Delete the file of entry 2, so that its reopen fails.
        fs::remove_file(&names[2]).expect("delete file 2");

        // Acquire all the other files again.
        for (i, entry) in entries.iter().enumerate().take(ENTRIES - 1) {
            let borrow = tracker.acquire(&mut ops, entry, SubFile::File0);
            if i != 2 {
                assert!(borrow.is_ok());
                let c = [i as u8];
                assert_eq!(Some(1), borrow.get().and_then(|mut f| f.write(0, &c)));
            } else {
                assert!(!borrow.is_ok());
            }
        }

        assert_eq!(
            ENTRIES - FILE_LIMIT as usize + ENTRIES - 2,
            count(FileDescriptorLimiterOp::CloseFile)
        );
        assert_eq!(ENTRIES - 2, count(FileDescriptorLimiterOp::ReopenFile));
        assert_eq!(1, count(FileDescriptorLimiterOp::FailReopenFile));

        // Doom the file of entry 1. Its name changes, and the file is moved.
        let mut key = entries[1].entry_file_key();
        tracker.doom(&entries[1], &mut key);
        let old_path = names[1].clone();
        entries[1].key.set(key);
        let new_path = entries[1].get_filename_for_subfile(SubFile::File0);
        assert!(new_path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("todelete_")));
        fs::rename(&old_path, &new_path).expect("move the doomed file");

        // Acquire everything again, this time reading.
        for (i, entry) in entries.iter().enumerate().take(ENTRIES - 1) {
            let borrow = tracker.acquire(&mut ops, entry, SubFile::File0);
            let mut read = [0u8; 1];
            let expected = i as u8;
            if i != 2 {
                assert!(borrow.is_ok());
                assert_eq!(Some(1), borrow.get().and_then(|mut f| f.read(0, &mut read)));
                assert_eq!(expected, read[0]);
            } else {
                assert!(!borrow.is_ok());
            }
        }

        assert_eq!(
            ENTRIES - FILE_LIMIT as usize + 2 * (ENTRIES - 2),
            count(FileDescriptorLimiterOp::CloseFile)
        );
        assert_eq!(
            2 * (ENTRIES - 2),
            count(FileDescriptorLimiterOp::ReopenFile)
        );
        assert_eq!(2, count(FileDescriptorLimiterOp::FailReopenFile));

        // The last file is still open and readable.
        let mut read = [0u8; 1];
        assert_eq!(
            Some(1),
            borrow_last.get().and_then(|mut f| f.read(0, &mut read))
        );
        assert_eq!(b'L', read[0]);
        drop(borrow_last);

        for entry in &entries {
            tracker.close(entry, SubFile::File0);
        }
        assert!(tracker.is_empty_for_testing());
    }
}
