// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `storage/browser/file_system/file_system_usage_cache.{h,cc}`.
//!
//! The usage of a file system origin is kept in a `.usage` file, with a dirty
//! count. Incognito usage is kept in memory instead.
//!
//! The C++ `base::File` is a `std::fs::File` here. The `base::OneShotTimer`
//! that closes idle files is a timer on a [`TaskQueue`], which the caller
//! supplies. The C++ sequence checks are not ported, since this type is not
//! `Send` and cannot leave its thread.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

// How long a cache file stays open without use.
const CLOSE_DELAY: TimeDelta = TimeDelta::from_secs(5);

// The most cache files that are kept open at once.
const MAX_HANDLE_CACHE_SIZE: usize = 2;

const USAGE_FILE_HEADER: [u8; 4] = *b"FSU5";

/// The size of a `.usage` file: the pickle header (4 bytes), the header
/// (`FSU5`), a bool (4 bytes, as `Pickle::WriteBool` writes an int), the dirty
/// count (4 bytes) and the usage (8 bytes).
pub const USAGE_FILE_SIZE: usize = 4 + USAGE_FILE_HEADER.len() + 4 + 4 + 8;

/// The file name of a usage file: `FileSystemUsageCache::kUsageFileName`.
pub const USAGE_FILE_NAME: &str = ".usage";

// The contents of a usage file, as `Read` returns them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct UsageRecord {
    is_valid: bool,
    dirty: u32,
    usage: i64,
}

/// The usage cache of one file system.
pub struct FileSystemUsageCache {
    queue: TaskQueue,
    // The pending timer that closes the cache files.
    timer: Option<TaskId>,
    // Incognito usages are kept in memory and are not written to disk.
    is_incognito: bool,
    incognito_usages: BTreeMap<PathBuf, Vec<u8>>,
    // Shared with the timer, which closes the files when it runs.
    cache_files: Rc<RefCell<BTreeMap<PathBuf, File>>>,
}

impl FileSystemUsageCache {
    /// `FileSystemUsageCache(is_incognito)`. The timer is posted on `queue`.
    pub fn new(is_incognito: bool, queue: TaskQueue) -> Self {
        Self {
            queue,
            timer: None,
            is_incognito,
            incognito_usages: BTreeMap::new(),
            cache_files: Rc::new(RefCell::new(BTreeMap::new())),
        }
    }

    /// Gets the size described in the `.usage` file, even if the dirty count is
    /// positive or the file is not valid. Returns `None` if the usage file is
    /// not available.
    pub fn get_usage(&mut self, usage_file_path: &Path) -> Option<i64> {
        self.read(usage_file_path).map(|record| record.usage)
    }

    /// Gets the dirty count in the `.usage` file. Returns `None` if the usage
    /// file is not available.
    pub fn get_dirty(&mut self, usage_file_path: &Path) -> Option<u32> {
        self.read(usage_file_path).map(|record| record.dirty)
    }

    /// Increments the dirty count in the `.usage` file. Returns false if no
    /// usage file is available.
    pub fn increment_dirty(&mut self, usage_file_path: &Path) -> bool {
        let new_handle = !self.has_cache_file_handle(usage_file_path);
        let Some(record) = self.read(usage_file_path) else {
            return false;
        };
        let success = self.write(
            usage_file_path,
            record.is_valid,
            record.dirty.wrapping_add(1),
            record.usage,
        );
        if success && record.dirty == 0 && new_handle {
            self.flush_file(usage_file_path);
        }
        success
    }

    /// Decrements the dirty count in the `.usage` file. Returns false if no
    /// usage file is available, or if the dirty count is zero.
    pub fn decrement_dirty(&mut self, usage_file_path: &Path) -> bool {
        let Some(record) = self.read(usage_file_path) else {
            return false;
        };
        if record.dirty == 0 {
            return false;
        }
        self.write(
            usage_file_path,
            record.is_valid,
            record.dirty - 1,
            record.usage,
        )
    }

    /// Asks the quota system to recalculate the usage of the origin, by marking
    /// the usage file as not valid. Returns false if no usage file is
    /// available.
    pub fn invalidate(&mut self, usage_file_path: &Path) -> bool {
        let Some(record) = self.read(usage_file_path) else {
            return false;
        };
        self.write(usage_file_path, false, record.dirty, record.usage)
    }

    /// Returns whether the usage file is valid. Returns false if no usage file
    /// is available.
    pub fn is_valid(&mut self, usage_file_path: &Path) -> bool {
        self.read(usage_file_path)
            .is_some_and(|record| record.is_valid)
    }

    /// Adds `delta` to the usage in the `.usage` file, and keeps the dirty
    /// count. The sum wraps around on overflow.
    pub fn atomic_update_usage_by_delta(&mut self, usage_file_path: &Path, delta: i64) -> bool {
        let Some(record) = self.read(usage_file_path) else {
            return false;
        };
        self.write(
            usage_file_path,
            record.is_valid,
            record.dirty,
            record.usage.wrapping_add(delta),
        )
    }

    /// Sets the size described in the `.usage` file. The file becomes valid,
    /// with a dirty count of zero.
    pub fn update_usage(&mut self, usage_file_path: &Path, fs_usage: i64) -> bool {
        self.write(usage_file_path, true, 0, fs_usage)
    }

    /// Returns whether the usage file exists.
    pub fn exists(&self, usage_file_path: &Path) -> bool {
        if self.is_incognito {
            return self.incognito_usages.contains_key(usage_file_path);
        }
        usage_file_path.exists()
    }

    /// Deletes the usage file. Returns whether it was deleted.
    pub fn delete(&mut self, usage_file_path: &Path) -> bool {
        self.close_cache_files();
        if self.is_incognito {
            return self.incognito_usages.remove(usage_file_path).is_some();
        }
        std::fs::remove_file(usage_file_path).is_ok()
    }

    /// Closes all cache files, and stops the timer.
    pub fn close_cache_files(&mut self) {
        self.cache_files.borrow_mut().clear();
        if let Some(timer) = self.timer.take() {
            self.queue.cancel(timer);
        }
    }

    // Reads the size, validity and dirty count of the usage file. Returns
    // `None` if there is no usage file, or if it does not have the format.
    fn read(&mut self, usage_file_path: &Path) -> Option<UsageRecord> {
        if usage_file_path.as_os_str().is_empty() {
            return None;
        }
        let mut buffer = [0u8; USAGE_FILE_SIZE];
        if !self.read_bytes(usage_file_path, &mut buffer) {
            return None;
        }
        let mut iter = PickleIterator::with_data(&buffer);
        if iter.read_bytes(USAGE_FILE_HEADER.len()) != Some(&USAGE_FILE_HEADER[..]) {
            return None;
        }
        // `ReadBool` reads a byte and skips the padding to 4 bytes, which is what
        // `WriteBool` wrote. A value is true if the byte is not zero.
        let is_valid = iter.read_bytes(4)?.first()? != &0;
        let dirty = iter.read_u32()?;
        let usage = iter.read_i64()?;
        Some(UsageRecord {
            is_valid,
            dirty,
            usage,
        })
    }

    // Writes the usage file. If the write fails, the file is deleted.
    fn write(&mut self, usage_file_path: &Path, is_valid: bool, dirty: u32, usage: i64) -> bool {
        let mut write_pickle = Pickle::new();
        write_pickle.write_bytes(&USAGE_FILE_HEADER);
        write_pickle.write_bool(is_valid);
        write_pickle.write_u32(dirty);
        write_pickle.write_i64(usage);
        if !self.write_bytes(usage_file_path, &write_pickle.as_bytes()) {
            self.delete(usage_file_path);
            return false;
        }
        true
    }

    // Returns the open cache file for `file_path`, opening it if needed, and
    // runs `use_file` on it. Returns `None` if the file cannot be opened.
    //
    // This is `GetFile` in C++, which returns a pointer. The file here stays
    // borrowed for the call only, since the timer shares the list of files.
    fn with_file<R>(
        &mut self,
        file_path: &Path,
        use_file: impl FnOnce(&mut File) -> R,
    ) -> Option<R> {
        // C++ NOTREACHED: the incognito cache never opens files.
        if self.is_incognito {
            return None;
        }
        if self.cache_files.borrow().len() >= MAX_HANDLE_CACHE_SIZE {
            self.close_cache_files();
        }
        self.schedule_close_timer();
        if !self.cache_files.borrow().contains_key(file_path) {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(file_path)
                .ok()?;
            self.cache_files
                .borrow_mut()
                .insert(file_path.to_path_buf(), file);
        }
        let mut cache_files = self.cache_files.borrow_mut();
        cache_files.get_mut(file_path).map(use_file)
    }

    // Reads the whole `buffer` from the start of the file. Returns false if the
    // file is not available, or is shorter than the buffer.
    fn read_bytes(&mut self, file_path: &Path, buffer: &mut [u8]) -> bool {
        if self.is_incognito {
            let Some(usage) = self.incognito_usages.get(file_path) else {
                return false;
            };
            // C++ CHECKs that the sizes match. Here a mismatch is an error.
            if usage.len() != buffer.len() {
                return false;
            }
            buffer.copy_from_slice(usage);
            return true;
        }
        self.with_file(file_path, |file| {
            file.seek(SeekFrom::Start(0)).is_ok() && file.read_exact(buffer).is_ok()
        })
        .unwrap_or(false)
    }

    // Writes all of `buffer` at the start of the file. For incognito usage,
    // the buffer is kept in memory.
    fn write_bytes(&mut self, file_path: &Path, buffer: &[u8]) -> bool {
        if self.is_incognito {
            let usage = self
                .incognito_usages
                .entry(file_path.to_path_buf())
                .or_insert_with(|| vec![0; buffer.len()]);
            // C++ CHECKs that the sizes match. Here a mismatch is an error.
            if usage.len() != buffer.len() {
                return false;
            }
            usage.copy_from_slice(buffer);
            return true;
        }
        self.with_file(file_path, |file| {
            file.seek(SeekFrom::Start(0)).is_ok() && file.write_all(buffer).is_ok()
        })
        .unwrap_or(false)
    }

    // Flushes the cache file to disk. For incognito usage, returns whether the
    // usage is kept.
    fn flush_file(&mut self, file_path: &Path) -> bool {
        if self.is_incognito {
            return self.incognito_usages.contains_key(file_path);
        }
        self.with_file(file_path, |file| file.sync_all().is_ok())
            .unwrap_or(false)
    }

    // Closes the cache files after `CLOSE_DELAY`. Restarts the timer if it runs.
    fn schedule_close_timer(&mut self) {
        if let Some(timer) = self.timer.take() {
            self.queue.cancel(timer);
        }
        let cache_files = Rc::clone(&self.cache_files);
        self.timer = Some(self.queue.post_delayed(CLOSE_DELAY, move || {
            cache_files.borrow_mut().clear();
        }));
    }

    fn has_cache_file_handle(&self, file_path: &Path) -> bool {
        let cache_files = self.cache_files.borrow();
        debug_assert!(cache_files.len() <= MAX_HANDLE_CACHE_SIZE);
        cache_files.contains_key(file_path)
    }
}

impl Drop for FileSystemUsageCache {
    fn drop(&mut self) {
        self.close_cache_files();
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    // A directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "file-system-usage-cache-test-{}-{id}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create the test directory");
            Self(path)
        }

        fn usage_file_path(&self) -> PathBuf {
            self.0.join(USAGE_FILE_NAME)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // Runs `test` once for a persistent cache and once for an incognito cache.
    fn for_each_incognito(test: impl Fn(&TempDir, &mut FileSystemUsageCache)) {
        for is_incognito in [false, true] {
            let dir = TempDir::new();
            let mut cache = FileSystemUsageCache::new(is_incognito, TaskQueue::default());
            test(&dir, &mut cache);
        }
    }

    #[test]
    fn usage_file_size_matches_the_pickle() {
        let mut pickle = Pickle::new();
        pickle.write_bytes(&USAGE_FILE_HEADER);
        pickle.write_bool(true);
        pickle.write_u32(0);
        pickle.write_i64(0);
        assert_eq!(pickle.as_bytes().len(), USAGE_FILE_SIZE);
    }

    #[test]
    fn create_test() {
        for_each_incognito(|dir, cache| {
            assert!(cache.update_usage(&dir.usage_file_path(), 0));
        });
    }

    #[test]
    fn set_size_test() {
        for_each_incognito(|dir, cache| {
            let size = 240122;
            let path = dir.usage_file_path();
            assert!(cache.update_usage(&path, size));
            assert_eq!(cache.get_usage(&path), Some(size));
        });
    }

    #[test]
    fn set_large_size_test() {
        for_each_incognito(|dir, cache| {
            let size = i64::MAX;
            let path = dir.usage_file_path();
            assert!(cache.update_usage(&path, size));
            assert_eq!(cache.get_usage(&path), Some(size));
        });
    }

    #[test]
    fn inc_and_get_size_test() {
        for_each_incognito(|dir, cache| {
            let path = dir.usage_file_path();
            assert!(cache.update_usage(&path, 98214));
            assert!(cache.increment_dirty(&path));
            assert_eq!(cache.get_dirty(&path), Some(1));
            assert_eq!(cache.get_usage(&path), Some(98214));
        });
    }

    #[test]
    fn dec_and_get_size_test() {
        for_each_incognito(|dir, cache| {
            let size = 71839;
            let path = dir.usage_file_path();
            assert!(cache.update_usage(&path, size));
            // DecrementDirty for dirty = 0 is invalid. It returns false.
            assert!(!cache.decrement_dirty(&path));
            assert_eq!(cache.get_usage(&path), Some(size));
        });
    }

    #[test]
    fn inc_dec_and_get_size_test() {
        for_each_incognito(|dir, cache| {
            let size = 198491;
            let path = dir.usage_file_path();
            assert!(cache.update_usage(&path, size));
            assert!(cache.increment_dirty(&path));
            assert!(cache.decrement_dirty(&path));
            assert_eq!(cache.get_usage(&path), Some(size));
        });
    }

    #[test]
    fn dec_inc_and_get_size_test() {
        for_each_incognito(|dir, cache| {
            let path = dir.usage_file_path();
            assert!(cache.update_usage(&path, 854238));
            // DecrementDirty for dirty = 0 is invalid. It returns false.
            assert!(!cache.decrement_dirty(&path));
            assert!(cache.increment_dirty(&path));
            // DecrementDirty returning false has no effect, so that dirty is not
            // -1 after it.
            assert_eq!(cache.get_dirty(&path), Some(1));
            assert_eq!(cache.get_usage(&path), Some(854238));
        });
    }

    #[test]
    fn many_incs_same_decs_and_get_size_test() {
        for_each_incognito(|dir, cache| {
            let size = 82412;
            let path = dir.usage_file_path();
            assert!(cache.update_usage(&path, size));
            for _ in 0..20 {
                assert!(cache.increment_dirty(&path));
            }
            for _ in 0..20 {
                assert!(cache.decrement_dirty(&path));
            }
            assert_eq!(cache.get_usage(&path), Some(size));
        });
    }

    #[test]
    fn many_incs_less_decs_and_get_size_test() {
        for_each_incognito(|dir, cache| {
            let path = dir.usage_file_path();
            assert!(cache.update_usage(&path, 19319));
            for _ in 0..20 {
                assert!(cache.increment_dirty(&path));
            }
            for _ in 0..19 {
                assert!(cache.decrement_dirty(&path));
            }
            assert_eq!(cache.get_dirty(&path), Some(1));
            assert_eq!(cache.get_usage(&path), Some(19319));
        });
    }

    #[test]
    fn get_size_without_cache_file_test() {
        for_each_incognito(|dir, cache| {
            assert_eq!(cache.get_usage(&dir.usage_file_path()), None);
        });
    }

    #[test]
    fn increment_dirty_without_cache_file_test() {
        for_each_incognito(|dir, cache| {
            assert!(!cache.increment_dirty(&dir.usage_file_path()));
        });
    }

    #[test]
    fn decrement_dirty_without_cache_file_test() {
        // The C++ test calls IncrementDirty here, not DecrementDirty. The same
        // call is made here.
        for_each_incognito(|dir, cache| {
            assert!(!cache.increment_dirty(&dir.usage_file_path()));
        });
    }
}
