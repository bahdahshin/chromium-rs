// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/disk_cache/mojo_backend_file_operations.h` and
//! `services/network/disk_cache/mojo_backend_file_operations.cc`.
//!
//! The C++ class calls the mojom `HttpCacheBackendFileOperations` with
//! synchronous calls. The mojo pipes of `chromium-mojom` are queued and cannot
//! wait for a reply, so the calls are the traits
//! [`HttpCacheBackendFileOperationsRemote`] and [`FileEnumeratorRemote`]. The
//! caller implements them over the mojo pipe. Only the cleanup is asynchronous,
//! and it is passed through as a callback, as the C++ does.
//!
//! Differences from the C++:
//!
//! - The mojom enums are not used. The flags of `OpenFile` are passed as the
//!   `u32` the caller gave, and the delete mode is the `DeleteFileMode` of
//!   `net-http-s4`, which the C++ converts to the mojom enum one to one.
//! - `OpenFile` gives an `io::Result<File>`. The C++ wraps the `base::File::Error`
//!   of a failed open in a `base::File`, which the port does the same way through
//!   [`BasicCacheFile::new`].
//! - The remote is shared (`Rc`), so `Unbind` and `Bind` keep one remote. The C++
//!   moves it, and leaves the old object with no remote.

use std::fs::File;
use std::io;
use std::path::Path;
use std::rc::Rc;

use net_disk_cache_s1::basic_cache_file::BasicCacheFile;
use net_http_s4::cache_file::CacheFile;
use net_http_s4::disk_cache::{
    BackendFileOperations, DeleteFileMode, FileEnumerationEntry, FileEnumerator, FileError,
    FileInfo, UnboundBackendFileOperations,
};
use net_http_s4::external::SequencedTaskRunner;

/// `base::File::FILE_OK`.
pub const FILE_OK: FileError = FileError(0);

/// The number of entries that one `GetNext` asks for.
const NUM_ENTRIES: u32 = 1000;

/// The synchronous calls of the mojom `HttpCacheBackendFileOperations`, which
/// `MojoBackendFileOperations` makes.
pub trait HttpCacheBackendFileOperationsRemote {
    /// `CreateDirectory(path, &result)`.
    fn create_directory(&self, path: &Path) -> bool;
    /// `PathExists(path, &result)`.
    fn path_exists(&self, path: &Path) -> bool;
    /// `DirectoryExists(path, &result)`.
    fn directory_exists(&self, path: &Path) -> bool;
    /// `OpenFile(path, flags, &file, &error)`. The file, or the error.
    fn open_file(&self, path: &Path, flags: u32) -> io::Result<File>;
    /// `DeleteFile(path, mode, &result)`.
    fn delete_file(&self, path: &Path, mode: DeleteFileMode) -> bool;
    /// `RenameFile(from_path, to_path, &error)`.
    fn rename_file(&self, from_path: &Path, to_path: &Path) -> FileError;
    /// `GetFileInfo(path, &info)`. `None` if the information cannot be read.
    fn get_file_info(&self, path: &Path) -> Option<FileInfo>;
    /// `EnumerateFiles(path, receiver)`: the enumerator, which the caller binds.
    fn enumerate_files(&self, path: &Path) -> Box<dyn FileEnumeratorRemote>;
    /// `CleanupDirectory(path, callback)`: `callback` runs once with the result.
    fn cleanup_directory(&self, path: &Path, callback: Box<dyn FnOnce(bool)>);
}

/// The entries of one `GetNext`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NextEntries {
    /// `entries`.
    pub entries: Vec<FileEnumerationEntry>,
    /// `has_seen_end`.
    pub has_seen_end: bool,
    /// `has_error`.
    pub has_error: bool,
}

/// The synchronous `GetNext` of the mojom `FileEnumerator`.
pub trait FileEnumeratorRemote {
    /// `GetNext(num_entries, &entries, &has_seen_end, &has_error)`.
    fn get_next(&self, num_entries: u32) -> NextEntries;
}

/// `FileEnumeratorImpl`: reads the entries of the enumerator in batches.
struct FileEnumeratorImpl {
    remote: Box<dyn FileEnumeratorRemote>,
    entries: Vec<FileEnumerationEntry>,
    has_seen_end: bool,
    has_error: bool,
    index: usize,
}

impl FileEnumeratorImpl {
    fn new(remote: Box<dyn FileEnumeratorRemote>) -> Self {
        Self {
            remote,
            entries: Vec::new(),
            has_seen_end: false,
            has_error: false,
            index: 0,
        }
    }
}

impl FileEnumerator for FileEnumeratorImpl {
    fn next(&mut self) -> Option<FileEnumerationEntry> {
        if self.has_seen_end {
            return None;
        }
        if self.index >= self.entries.len() {
            self.index = 0;
            self.entries.clear();
            let batch = self.remote.get_next(NUM_ENTRIES);
            self.entries = batch.entries;
            self.has_seen_end = batch.has_seen_end;
            self.has_error = batch.has_error;
        }
        if self.entries.is_empty() {
            if self.has_seen_end {
                return None;
            }
            self.has_error = true;
            self.has_seen_end = true;
            return None;
        }
        let entry = self.entries.get(self.index)?.clone();
        self.index += 1;
        Some(entry)
    }

    fn has_error(&self) -> bool {
        self.has_error
    }
}

/// `network::MojoBackendFileOperations`: the file operations of a disk cache
/// that runs in the browser, through the remote.
pub struct MojoBackendFileOperations {
    remote: Rc<dyn HttpCacheBackendFileOperationsRemote>,
    /// `remote_`'s task runner. The calls are made on the caller's thread, so
    /// the runner is kept only for `Bind` and `Unbind`.
    _task_runner: Option<Rc<dyn SequencedTaskRunner>>,
}

impl MojoBackendFileOperations {
    /// The constructor: `remote` is the pipe, which runs on `task_runner`.
    pub fn new(
        remote: Rc<dyn HttpCacheBackendFileOperationsRemote>,
        task_runner: Option<Rc<dyn SequencedTaskRunner>>,
    ) -> Self {
        Self {
            remote,
            _task_runner: task_runner,
        }
    }
}

impl BackendFileOperations for MojoBackendFileOperations {
    fn create_directory(&mut self, path: &Path) -> bool {
        self.remote.create_directory(path)
    }

    fn path_exists(&mut self, path: &Path) -> bool {
        self.remote.path_exists(path)
    }

    fn directory_exists(&mut self, path: &Path) -> bool {
        self.remote.directory_exists(path)
    }

    fn open_file(&mut self, path: &Path, flags: u32) -> Box<dyn CacheFile> {
        Box::new(BasicCacheFile::new(self.remote.open_file(path, flags)))
    }

    fn delete_file(&mut self, path: &Path, mode: DeleteFileMode) -> bool {
        self.remote.delete_file(path, mode)
    }

    fn replace_file(&mut self, from_path: &Path, to_path: &Path, error: &mut FileError) -> bool {
        let rename_error = self.remote.rename_file(from_path, to_path);
        *error = rename_error;
        rename_error == FILE_OK
    }

    fn get_file_info(&mut self, path: &Path) -> Option<FileInfo> {
        self.remote.get_file_info(path)
    }

    fn enumerate_files(&mut self, path: &Path) -> Box<dyn FileEnumerator> {
        Box::new(FileEnumeratorImpl::new(self.remote.enumerate_files(path)))
    }

    fn cleanup_directory(&mut self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
        self.remote.cleanup_directory(path, callback);
    }

    fn unbind(&mut self) -> Box<dyn UnboundBackendFileOperations> {
        Box::new(UnboundMojoBackendFileOperations {
            remote: self.remote.clone(),
        })
    }

    fn is_encrypted(&self) -> bool {
        false
    }
}

/// `network::UnboundMojoBackendFileOperations`: the remote, until it is bound to
/// a task runner.
pub struct UnboundMojoBackendFileOperations {
    remote: Rc<dyn HttpCacheBackendFileOperationsRemote>,
}

impl UnboundMojoBackendFileOperations {
    /// The constructor, from the remote.
    pub fn new(remote: Rc<dyn HttpCacheBackendFileOperationsRemote>) -> Self {
        Self { remote }
    }
}

impl UnboundBackendFileOperations for UnboundMojoBackendFileOperations {
    fn bind(&mut self, task_runner: Rc<dyn SequencedTaskRunner>) -> Box<dyn BackendFileOperations> {
        Box::new(MojoBackendFileOperations::new(
            self.remote.clone(),
            Some(task_runner),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::path::PathBuf;

    use chromium_base::time::Time;
    use net_http_s4::external::OnceClosure;

    /// The enumerator that the test fills with batches.
    struct FakeEnumerator {
        batches: RefCell<VecDeque<NextEntries>>,
    }

    impl FileEnumeratorRemote for FakeEnumerator {
        fn get_next(&self, num_entries: u32) -> NextEntries {
            assert_eq!(NUM_ENTRIES, num_entries);
            self.batches
                .borrow_mut()
                .pop_front()
                .expect("GetNext was called after the last batch")
        }
    }

    /// The remote that the test answers. `rename_error` is the result of
    /// `RenameFile`, and `enumerator` is the enumerator it creates.
    struct FakeRemote {
        rename_error: FileError,
        batches: Vec<NextEntries>,
        created_directories: RefCell<Vec<PathBuf>>,
        cleanup_result: bool,
    }

    impl HttpCacheBackendFileOperationsRemote for FakeRemote {
        fn create_directory(&self, path: &Path) -> bool {
            self.created_directories
                .borrow_mut()
                .push(path.to_path_buf());
            true
        }

        fn path_exists(&self, _path: &Path) -> bool {
            false
        }

        fn directory_exists(&self, _path: &Path) -> bool {
            false
        }

        fn open_file(&self, _path: &Path, _flags: u32) -> io::Result<File> {
            Err(io::Error::other("no file in this test"))
        }

        fn delete_file(&self, _path: &Path, _mode: DeleteFileMode) -> bool {
            false
        }

        fn rename_file(&self, _from_path: &Path, _to_path: &Path) -> FileError {
            self.rename_error
        }

        fn get_file_info(&self, _path: &Path) -> Option<FileInfo> {
            None
        }

        fn enumerate_files(&self, _path: &Path) -> Box<dyn FileEnumeratorRemote> {
            Box::new(FakeEnumerator {
                batches: RefCell::new(self.batches.clone().into()),
            })
        }

        fn cleanup_directory(&self, _path: &Path, callback: Box<dyn FnOnce(bool)>) {
            callback(self.cleanup_result);
        }
    }

    /// A task runner that drops the tasks, since these tests make no task.
    struct FakeTaskRunner;

    impl SequencedTaskRunner for FakeTaskRunner {
        fn post_task(&self, _task: OnceClosure) {}
    }

    fn entry(name: &str) -> FileEnumerationEntry {
        FileEnumerationEntry::new(PathBuf::from(name), 1, Time::default(), Time::default())
    }

    fn remote(rename_error: FileError, batches: Vec<NextEntries>) -> Rc<FakeRemote> {
        Rc::new(FakeRemote {
            rename_error,
            batches,
            created_directories: RefCell::default(),
            cleanup_result: true,
        })
    }

    #[test]
    fn enumerator_reads_batches_until_the_end() {
        let batches = vec![
            NextEntries {
                entries: vec![entry("a"), entry("b")],
                has_seen_end: false,
                has_error: false,
            },
            NextEntries {
                entries: Vec::new(),
                has_seen_end: true,
                has_error: false,
            },
        ];
        let mut files = MojoBackendFileOperations::new(remote(FILE_OK, batches), None);
        let mut enumerator = files.enumerate_files(Path::new("/cache"));
        assert_eq!(Some(entry("a")), enumerator.next());
        assert_eq!(Some(entry("b")), enumerator.next());
        assert_eq!(None, enumerator.next());
        assert!(!enumerator.has_error());
        // The end has been seen, so no more batches are asked for.
        assert_eq!(None, enumerator.next());
    }

    #[test]
    fn enumerator_reports_error_for_empty_batch_without_end() {
        let batches = vec![NextEntries {
            entries: Vec::new(),
            has_seen_end: false,
            has_error: false,
        }];
        let mut files = MojoBackendFileOperations::new(remote(FILE_OK, batches), None);
        let mut enumerator = files.enumerate_files(Path::new("/cache"));
        assert_eq!(None, enumerator.next());
        assert!(enumerator.has_error());
        assert_eq!(None, enumerator.next());
    }

    #[test]
    fn enumerator_keeps_the_error_of_a_batch() {
        let batches = vec![NextEntries {
            entries: vec![entry("a")],
            has_seen_end: true,
            has_error: true,
        }];
        let mut files = MojoBackendFileOperations::new(remote(FILE_OK, batches), None);
        let mut enumerator = files.enumerate_files(Path::new("/cache"));
        assert_eq!(Some(entry("a")), enumerator.next());
        assert_eq!(None, enumerator.next());
        assert!(enumerator.has_error());
    }

    #[test]
    fn replace_file_reports_the_rename_error() {
        let mut files = MojoBackendFileOperations::new(remote(FileError(-1), Vec::new()), None);
        let mut error = FILE_OK;
        assert!(!files.replace_file(Path::new("a"), Path::new("b"), &mut error));
        assert_eq!(FileError(-1), error);

        let mut files = MojoBackendFileOperations::new(remote(FILE_OK, Vec::new()), None);
        let mut error = FileError(-1);
        assert!(files.replace_file(Path::new("a"), Path::new("b"), &mut error));
        assert_eq!(FILE_OK, error);
    }

    #[test]
    fn unbound_operations_bind_to_the_same_remote() {
        let shared = remote(FILE_OK, Vec::new());
        let mut files = MojoBackendFileOperations::new(shared.clone(), None);
        let mut unbound = files.unbind();
        let calls_before = shared.created_directories.borrow().len();
        let mut bound = unbound.bind(Rc::new(FakeTaskRunner));
        assert!(bound.create_directory(Path::new("/x")));
        assert_eq!(calls_before + 1, shared.created_directories.borrow().len());
    }

    #[test]
    fn cleanup_directory_passes_the_result_to_the_callback() {
        let shared = remote(FILE_OK, Vec::new());
        let mut files = MojoBackendFileOperations::new(shared, None);
        let result = Rc::new(Cell::new(false));
        let result_for_callback = result.clone();
        files.cleanup_directory(
            Path::new("/cache"),
            Box::new(move |ok| result_for_callback.set(ok)),
        );
        assert!(result.get());
    }
}
