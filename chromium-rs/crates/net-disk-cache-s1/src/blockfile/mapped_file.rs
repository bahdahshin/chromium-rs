// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/mapped_file.{h,cc}` and
//! `mapped_file_posix.cc`: a file whose first bytes (the header and the bitmap
//! of a block file) are mapped in memory.
//!
//! The C++ class maps the file with `mmap(MAP_SHARED)`, which safe Rust cannot
//! do without a library. Here the mapped region is a copy in memory, which is
//! written back to the file by [`MappedFile::flush`] and when the object is
//! dropped. Until then, the file does not show the changes made through
//! [`MappedFile::as_span`]. The C++ `Flush` does nothing on POSIX, because the
//! shared mapping is already coherent with the file.

use std::ops::{Deref, DerefMut};
use std::path::Path;

use net_http_s4::disk_cache::FileSystem;

use crate::blockfile::file::File;
use crate::blockfile::file_block::FileBlock;

/// `MappedFile`: a memory mapped file used to access block files.
///
/// The header and the bitmap of a block file stay in memory, and the blocks
/// are read and written asynchronously, most of the time.
pub struct MappedFile {
    /// The base class, `File(true)`: mixed mode.
    file: File,
    /// `init_`: set by [`MappedFile::init`], even if it fails later.
    init: bool,
    /// `view_size_`: the size of the mapped region, `buffer_`.
    view_size: usize,
    /// `buffer_`: the mapped region, or `None` if it is not mapped.
    buffer: Option<Vec<u8>>,
}

impl Default for MappedFile {
    /// `MappedFile()`.
    fn default() -> Self {
        Self {
            file: File::with_mixed_mode(true),
            init: false,
            view_size: 0,
            buffer: None,
        }
    }
}

impl MappedFile {
    /// `MappedFile()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Init(name, size)`: opens `name`, and maps `size` bytes of it. If `size` is
    /// 0, the whole file is mapped. Returns true if a buffer was returned, which
    /// is the `void*` result of C++ that is not null.
    ///
    /// The mapped region is a copy of the file's first bytes, and the rest of
    /// the region is zero. Then the first `temp_len` bytes of the file are read,
    /// to detect hardware failures in the headers. If that read fails, the
    /// result is false, but the region stays mapped, as in C++.
    pub fn init(&mut self, file_system: &dyn FileSystem, name: &Path, size: usize) -> bool {
        debug_assert!(!self.init);
        if self.init || !self.file.init(file_system, name) {
            return false;
        }
        let temp_len = if size != 0 { size } else { 4096 };
        let mut size = size;
        if size == 0 {
            size = self.file.get_length();
        }
        // `mmap` fails for a zero size.
        self.init = true;
        if size == 0 {
            self.buffer = None;
        } else {
            // The region shows the file's bytes. A failed read leaves zeros, and
            // the check of the headers below reports it.
            let mut region = vec![0u8; size];
            let copied = size.min(self.file.get_length());
            self.file.read(&mut region[..copied], 0);
            self.buffer = Some(region);
            self.view_size = size;
        }
        // Make sure we detect hardware failures reading the headers.
        let mut temp = vec![0u8; temp_len];
        if !self.file.read(&mut temp, 0) {
            return false;
        }
        self.buffer.is_some()
    }

    /// `buffer()`: the mapped region, or `None` if it is not mapped.
    pub fn buffer(&self) -> Option<&[u8]> {
        self.buffer.as_deref()
    }

    /// `as_span()`: a view of the mapped region. It is empty if nothing is
    /// mapped.
    pub fn as_span(&mut self) -> &mut [u8] {
        match self.buffer.as_mut() {
            Some(buffer) => buffer.as_mut_slice(),
            None => &mut [],
        }
    }

    /// `Load(block)`: reads `block` from the file, after the mapped region.
    /// Synchronous.
    pub fn load(&mut self, block: &mut dyn FileBlock) -> bool {
        let offset = (block.offset() as usize).wrapping_add(self.view_size);
        self.file.read(block.as_span(), offset)
    }

    /// `Store(block)`: writes `block` to the file, after the mapped region.
    /// Synchronous.
    pub fn store(&mut self, block: &mut dyn FileBlock) -> bool {
        let offset = (block.offset() as usize).wrapping_add(self.view_size);
        self.file.write(block.as_span(), offset)
    }

    /// `Flush()`: writes the mapped region back to the file. Synchronous.
    ///
    /// Unlike the C++ `FlushViewOfFile`, which writes only the changed pages,
    /// this writes the whole region, even when nothing changed. When the region
    /// is larger than the file (`init` was given a larger size), the write
    /// extends the file to the size of the region.
    pub fn flush(&mut self) {
        if let Some(buffer) = self.buffer.as_ref() {
            self.file.write(buffer, 0);
        }
    }

    /// `Preload()`: reads the whole file, to make sure that it can be read.
    /// Returns false if the read fails.
    pub fn preload(&mut self) -> bool {
        let file_len = self.file.get_length();
        let mut buf = vec![0u8; file_len];
        self.file.read(&mut buf, 0)
    }

    /// The file, for the operations of the base class `File`.
    pub fn file(&mut self) -> &mut File {
        &mut self.file
    }
}

impl Drop for MappedFile {
    /// `~MappedFile()`: releases the mapping. The copy is written back first, as
    /// the shared mapping of C++ would already have written it.
    fn drop(&mut self) {
        if !self.init {
            return;
        }
        if self.buffer.is_some() {
            self.flush();
        }
    }
}

/// `ScopedFlush`: calls `Flush()` on the file when the scope ends.
pub struct ScopedFlush<'a> {
    file: &'a mut MappedFile,
}

impl<'a> ScopedFlush<'a> {
    /// `ScopedFlush(MappedFile* file)`.
    pub fn new(file: &'a mut MappedFile) -> Self {
        Self { file }
    }
}

impl Deref for ScopedFlush<'_> {
    type Target = MappedFile;

    fn deref(&self) -> &MappedFile {
        self.file
    }
}

impl DerefMut for ScopedFlush<'_> {
    fn deref_mut(&mut self) -> &mut MappedFile {
        self.file
    }
}

impl Drop for ScopedFlush<'_> {
    /// `~ScopedFlush()`: calls `Flush()`.
    fn drop(&mut self) {
        self.file.flush();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::fs::{self, OpenOptions};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use net_http_s4::cache_file::CacheFile;
    use net_http_s4::disk_cache::{
        FileEnumerationEntry, FileError, FileInfo, FileSystem, SimpleFileEnumerator,
    };
    use net_http_s4::external::{OnceClosure, SequencedTaskRunner};

    use super::*;
    use crate::basic_cache_file::BasicCacheFile;
    use crate::blockfile::file::FileIoCallback;
    use crate::cache_util;

    /// Runs each task when it is posted.
    struct InlineRunner;

    impl SequencedTaskRunner for InlineRunner {
        fn post_task(&self, task: OnceClosure) {
            task();
        }
    }

    /// Keeps the posted tasks until `run_until_idle`.
    #[derive(Default)]
    struct QueueRunner {
        tasks: RefCell<VecDeque<OnceClosure>>,
    }

    impl QueueRunner {
        fn run_until_idle(&self) {
            loop {
                let task = self.tasks.borrow_mut().pop_front();
                let Some(task) = task else {
                    break;
                };
                task();
            }
        }
    }

    impl SequencedTaskRunner for QueueRunner {
        fn post_task(&self, task: OnceClosure) {
            self.tasks.borrow_mut().push_back(task);
        }
    }

    /// The file system of the tests, over the real one.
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
            let entries = fs::read_dir(path)
                .map(|entries| entries.map_while(Result::ok).collect::<Vec<_>>())
                .unwrap_or_default();
            let mut paths = entries
                .into_iter()
                .map(|entry| entry.path())
                .collect::<Vec<_>>();
            paths.reverse();
            Box::new(Listing { paths })
        }

        fn cleanup_directory(&self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
            callback(cache_util::cleanup_directory_sync(&InlineRunner, path));
        }
    }

    /// The entries of a directory listing, for `enumerate_files`.
    struct Listing {
        paths: Vec<PathBuf>,
    }

    impl SimpleFileEnumerator for Listing {
        fn next(&mut self) -> Option<FileEnumerationEntry> {
            let path = self.paths.pop()?;
            let size = fs::metadata(&path)
                .map(|metadata| metadata.len())
                .unwrap_or(0);
            Some(FileEnumerationEntry::new(
                path,
                i64::try_from(size).unwrap_or(i64::MAX),
                Default::default(),
                Default::default(),
            ))
        }

        fn has_error(&self) -> bool {
            false
        }
    }

    static NEXT_FILE: AtomicUsize = AtomicUsize::new(0);

    /// A temporary file of `size` zero bytes, removed when the test ends.
    struct TempFile(PathBuf);

    impl TempFile {
        fn create(size: u64) -> Self {
            let n = NEXT_FILE.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir()
                .join(format!("disk-cache-mapped-file-{}-{n}", std::process::id()));
            let file = fs::File::create(&path).expect("create the test file");
            file.set_len(size).expect("set the length of the test file");
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    /// The callbacks of the asynchronous operations in the test.
    struct CallbackTest {
        ids: Rc<RefCell<Vec<i32>>>,
        id: i32,
    }

    impl FileIoCallback for CallbackTest {
        fn on_file_io_complete(&self, _bytes_copied: i32) {
            self.ids.borrow_mut().push(self.id);
        }
    }

    /// The pattern that the buffers of the test are filled with.
    fn fill_pattern(buffer: &mut [u8]) {
        for (i, byte) in buffer.iter_mut().enumerate() {
            *byte = (i % 251) as u8 + 1;
        }
    }

    #[test]
    fn mapped_file_sync_io() {
        let temp = TempFile::create(4 * 1024 * 1024);
        let mut file = MappedFile::new();
        assert!(file.init(&OsFileSystem, &temp.0, 8192));
        let mut buffer1 = [0u8; 20];
        fill_pattern(&mut buffer1);
        buffer1[..b"the data".len()].copy_from_slice(b"the data");
        buffer1[b"the data".len()] = 0;
        assert!(file.file().write(&buffer1, 8192));
        let mut buffer2 = [0u8; 20];
        assert!(file.file().read(&mut buffer2, 8192));
        assert_eq!(buffer1, buffer2);
    }

    #[test]
    fn mapped_file_async_io() {
        let temp = TempFile::create(4 * 1024 * 1024);
        let mut file = MappedFile::new();
        assert!(file.init(&OsFileSystem, &temp.0, 8192));
        let runner = Rc::new(QueueRunner::default());
        file.file().set_reply_task_runner(runner.clone());
        let ids = Rc::new(RefCell::new(Vec::new()));
        let callback = Rc::new(CallbackTest {
            ids: Rc::clone(&ids),
            id: 1,
        });
        let mut buffer1 = [0u8; 20];
        fill_pattern(&mut buffer1);
        buffer1[..b"the data".len()].copy_from_slice(b"the data");
        buffer1[b"the data".len()] = 0;
        let mut completed = true;
        assert!(file.file().write_async(
            &buffer1,
            1024 * 1024,
            Some(callback.clone()),
            Some(&mut completed),
        ));
        // The callback is always posted, so the operation is not completed yet.
        assert!(!completed);
        runner.run_until_idle();
        assert_eq!(ids.borrow().len(), 1);

        let mut buffer2 = [0u8; 20];
        assert!(file.file().read_async(
            &mut buffer2,
            1024 * 1024,
            Some(callback.clone()),
            Some(&mut completed),
        ));
        assert!(!completed);
        runner.run_until_idle();
        assert_eq!(ids.borrow().len(), 2);
        assert_eq!(buffer1, buffer2);
    }

    #[test]
    fn mapped_file_flushes_on_drop() {
        let temp = TempFile::create(64 * 1024);
        {
            let mut file = MappedFile::new();
            assert!(file.init(&OsFileSystem, &temp.0, 4096));
            file.as_span()[0] = 0x5a;
            file.flush();
        }
        let bytes = fs::read(&temp.0).expect("read the test file");
        assert_eq!(bytes[0], 0x5a);
    }
}
