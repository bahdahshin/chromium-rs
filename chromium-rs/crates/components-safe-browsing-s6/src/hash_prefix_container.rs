// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The base of the hash prefix containers: the trait that stores the sorted
//! hash prefixes, and the file handling that they share.
//!
//! Port of `components/safe_browsing/core/browser/db/hash_prefix_container.{h,cc}`.
//!
//! Difference from the C++: the C++ maps each hash prefix file into memory
//! with `base::MemoryMappedFile`. Safe Rust has no memory mapping, so the
//! contents are read into a `Vec<u8>`. The size checks and the views are the
//! same.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_DatabaseInfo_StoreInfo_PrefixSet as PrefixSet;
use components_safe_browsing_s1::sb_store_file_format::SbStoreFileFormat;
use components_safe_browsing_s4::sb_protocol_manager_util::{HashPrefixStr, PrefixSize};

use crate::file_error::os_error_to_file_error;
use crate::histograms::histograms;
use crate::task_runner::{current_default, SequencedTaskRunner};

/// `HashPrefixes`: the sorted list of hash prefixes, as bytes.
pub type HashPrefixes = Vec<u8>;

/// `HashPrefixesView`.
pub type HashPrefixesView<'a> = &'a [u8];

/// `HashPrefixMapView`: the hash prefix lists by prefix size.
pub type HashPrefixMapView<'a> = BTreeMap<PrefixSize, HashPrefixesView<'a>>;

/// The default size of the write buffer, in bytes (`kDefaultBufferSize`).
pub const DEFAULT_BUFFER_SIZE: usize = 1024 * 512;

/// `HashPrefixContainer::WriteError`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum WriteError {
    FileWriteError = 0,
    InvalidTotalSize = 1,
    FileNotFound = 2,
    FileSizeMismatch = 3,
    FailedMmap = 4,
    MmapSizeMismatch = 5,
}

/// `HashPrefixContainer::WriteError::kMaxValue`.
pub const WRITE_ERROR_MAX_VALUE: WriteError = WriteError::MmapSizeMismatch;

/// `HashPrefixContainer::FinalizedFileInfo`: a written hash prefix file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinalizedFileInfo {
    /// The extension generated for the written file.
    pub extension: String,
    /// The total size in bytes of the written file.
    pub file_size: u64,
}

/// `HashPrefixContainer::WriteSession`. It is kept alive until the file format
/// is committed to disk.
pub trait WriteSession {}

/// `HashPrefixContainer::GetPath`: the path of the hash prefix file with
/// `extension`, which is `store_path` with the extension appended, as
/// `base::FilePath::AddExtensionASCII` does it.
///
/// A store path whose base name is empty, `.` or `..` gives an empty path. An
/// empty extension, or `.`, gives the store path. An extension that starts
/// with `.` is appended without a second dot.
pub fn get_path(store_path: &Path, extension: &str) -> PathBuf {
    let base_name_is_special = match store_path.file_name() {
        None => true,
        Some(name) => name == "." || name == "..",
    };
    if base_name_is_special {
        return PathBuf::new();
    }
    if extension.is_empty() || extension == "." {
        return store_path.to_path_buf();
    }
    let mut path = store_path.as_os_str().to_owned();
    let ends_with_dot = path.as_encoded_bytes().last() == Some(&b'.');
    let needs_separator = !extension.starts_with('.') && !ends_with_dot;
    if needs_separator {
        path.push(".");
    }
    path.push(extension);
    PathBuf::from(path)
}

/// `LogWriteError`: records `error` in the metric of the store and the total.
fn log_write_error(error: WriteError, metric_prefix: &str) {
    histograms().record(
        &format!("SafeBrowsing.{metric_prefix}WriteError"),
        error as i64,
    );
    histograms().record("SafeBrowsing.SBStoreWriteError", error as i64);
}

/// `HashPrefixMatches`: whether `prefix` is among the prefixes of `size` bytes
/// in `[start, end)` of `prefixes`, which are sorted.
pub fn hash_prefix_matches(
    prefix: &[u8],
    prefixes: HashPrefixesView<'_>,
    size: PrefixSize,
    start: usize,
    end: usize,
) -> bool {
    // The `std::binary_search` of the C++, over the prefixes as a sorted list.
    let element = |index: usize| -> &[u8] {
        index
            .checked_mul(size)
            .and_then(|from| prefixes.get(from..from.checked_add(size)?))
            .unwrap_or(&[])
    };
    let (mut low, mut high) = (start, end);
    while low < high {
        let middle = low + (high - low) / 2;
        if element(middle) < prefix {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low < end && !(prefix < element(low))
}

/// `HashPrefixContainer::BufferedFileWriter`: writes a hash prefix file, and
/// buffers the writes to avoid a write call for each hash prefix. The file is
/// deleted if [`BufferedFileWriter::finish`] is never called.
#[derive(Debug)]
pub struct BufferedFileWriter {
    extension: String,
    path: PathBuf,
    prefix_size: PrefixSize,
    buffer_size: usize,
    cur_size: usize,
    file: Option<File>,
    buffer: Vec<u8>,
    has_error: bool,
    metric_prefix: String,
}

impl BufferedFileWriter {
    /// Creates the file, which overwrites a file of the same name.
    pub fn new(
        store_path: &Path,
        prefix_size: PrefixSize,
        buffer_size: usize,
        extension: &str,
        metric_prefix: &str,
    ) -> Self {
        let path = get_path(store_path, extension);
        let opened = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path);
        let (file, has_error) = match opened {
            Ok(file) => (Some(file), false),
            Err(error) => {
                let file_error = os_error_to_file_error(&error);
                histograms().record(
                    &format!("SafeBrowsing.{metric_prefix}FileOpenError"),
                    -(file_error.value() as i64),
                );
                histograms().record(
                    "SafeBrowsing.SBStoreFileOpenError",
                    -(file_error.value() as i64),
                );
                (None, true)
            }
        };
        Self {
            extension: extension.to_owned(),
            path,
            prefix_size,
            buffer_size,
            cur_size: 0,
            file,
            buffer: Vec::with_capacity(buffer_size),
            has_error,
            metric_prefix: metric_prefix.to_owned(),
        }
    }

    /// Writes `data`, through the buffer.
    pub fn write(&mut self, data: HashPrefixesView<'_>) {
        if self.has_error {
            return;
        }

        self.cur_size = self.cur_size.wrapping_add(data.len());

        if self.buffer.len().wrapping_add(data.len()) >= self.buffer_size {
            self.flush();
        }

        if data.len() > self.buffer_size {
            self.write_to_file(data);
        } else {
            self.buffer.extend_from_slice(data);
        }
    }

    /// Writes the rest of the buffer, closes the file, and reports whether the
    /// file is complete: no error, and a whole number of prefixes.
    pub fn finish(&mut self) -> bool {
        self.flush();
        self.file = None;
        !self.has_error && self.cur_size.checked_rem(self.prefix_size) == Some(0)
    }

    /// The number of bytes written so far.
    pub fn get_file_size(&self) -> usize {
        self.cur_size
    }

    /// The extension of the file.
    pub fn extension(&self) -> &str {
        &self.extension
    }

    /// Whether a write or the opening of the file failed.
    pub fn has_error(&self) -> bool {
        self.has_error
    }

    fn flush(&mut self) {
        let buffer = std::mem::take(&mut self.buffer);
        self.write_to_file(&buffer);
        self.buffer = buffer;
        self.buffer.clear();
    }

    fn write_to_file(&mut self, data: HashPrefixesView<'_>) {
        if self.has_error || data.is_empty() {
            return;
        }

        let result = match self.file.as_mut() {
            Some(file) => file.write_all(data),
            None => Err(std::io::Error::other("the file is closed")),
        };
        if let Err(error) = result {
            self.has_error = true;
            let file_error = os_error_to_file_error(&error);
            histograms().record(
                &format!("SafeBrowsing.{}FileWriteError", self.metric_prefix),
                -(file_error.value() as i64),
            );
            histograms().record(
                "SafeBrowsing.SBStoreFileWriteError",
                -(file_error.value() as i64),
            );
        }
    }
}

impl Drop for BufferedFileWriter {
    /// The file was never finished, so it is deleted now.
    fn drop(&mut self) {
        if self.file.is_some() || self.has_error {
            self.file = None;
            let _ignored = fs::remove_file(&self.path);
        }
    }
}

/// `HashPrefixContainer::FileInfo`: manages the file of one prefix size, and
/// writes out the updates.
#[derive(Debug)]
pub struct FileInfo {
    store_path: PathBuf,
    prefix_size: PrefixSize,
    extension: String,
    /// The contents of the file, once it is readable.
    file: Option<Vec<u8>>,
    writer: Option<Box<BufferedFileWriter>>,
}

impl FileInfo {
    /// `FileInfo(store_path, size)`.
    pub fn new(store_path: &Path, size: PrefixSize) -> Self {
        Self {
            store_path: store_path.to_path_buf(),
            prefix_size: size,
            extension: String::new(),
            file: None,
            writer: None,
        }
    }

    /// Reads the file with `extension`, after checking that its size is
    /// `expected_file_size`. `initialize_after_write` controls the extra
    /// logging of the write path. Returns false if the file cannot be used.
    ///
    /// # Panics
    ///
    /// Panics if the file is already readable and has another size, as the
    /// C++ `CHECK_EQ` does.
    pub fn initialize(
        &mut self,
        extension: &str,
        expected_file_size: u64,
        initialize_after_write: bool,
        metric_prefix: &str,
    ) -> bool {
        self.extension = extension.to_owned();
        // Make sure the file size is correct before reading the file.
        let path = get_path(&self.store_path, extension);
        let Some(actual_file_size) = fs::metadata(&path).ok().map(|meta| meta.len()) else {
            if initialize_after_write {
                log_write_error(WriteError::FileNotFound, metric_prefix);
            }
            return false;
        };
        if actual_file_size != expected_file_size {
            if initialize_after_write {
                log_write_error(WriteError::FileSizeMismatch, metric_prefix);
            }
            return false;
        }

        if let Some(bytes) = &self.file {
            assert_eq!(bytes.len() as u64, expected_file_size);
            return true;
        }

        let Ok(bytes) = fs::read(&path) else {
            if initialize_after_write {
                log_write_error(WriteError::FailedMmap, metric_prefix);
            }
            return false;
        };
        // As in C++, the contents stay readable even when their size is wrong.
        let mapped_len = bytes.len() as u64;
        self.file = Some(bytes);
        if mapped_len != actual_file_size {
            if initialize_after_write {
                log_write_error(WriteError::MmapSizeMismatch, metric_prefix);
            }
            return false;
        }

        true
    }

    /// Finishes the writer, and returns the file information if the file is
    /// complete. The writer is kept on failure.
    ///
    /// # Panics
    ///
    /// Panics if there is no writer.
    pub fn finalize(&mut self, metric_prefix: &str) -> Option<FinalizedFileInfo> {
        let Some(writer) = self.writer.as_mut() else {
            unreachable!("Finalize needs a writer");
        };
        if !writer.finish() {
            if writer.has_error() {
                log_write_error(WriteError::FileWriteError, metric_prefix);
            } else if self.prefix_size == 0 || writer.get_file_size() % self.prefix_size != 0 {
                log_write_error(WriteError::InvalidTotalSize, metric_prefix);
            }
            return None;
        }

        let info = FinalizedFileInfo {
            extension: writer.extension().to_owned(),
            file_size: writer.get_file_size() as u64,
        };
        self.writer = None;
        Some(info)
    }

    /// The contents of the readable file.
    ///
    /// # Panics
    ///
    /// Panics if the file is not readable, as the C++ `CHECK` does.
    pub fn get_view(&self) -> HashPrefixesView<'_> {
        let Some(bytes) = self.file.as_deref() else {
            unreachable!("GetView needs a readable file");
        };
        bytes
    }

    /// Whether the file has been read, so that its contents can be used.
    pub fn is_readable(&self) -> bool {
        self.file.is_some()
    }

    /// The hash prefix that matches `full_hash`, or an empty value.
    ///
    /// # Panics
    ///
    /// Panics if the file is not readable, and if the prefix size is zero.
    pub fn matches(&self, full_hash: &[u8]) -> HashPrefixStr {
        let hash_prefix = full_hash
            .get(..self.prefix_size.min(full_hash.len()))
            .unwrap_or(&[])
            .to_vec();
        let prefixes = self.get_view();

        let start: u32 = 0;
        let end = (prefixes.len() / self.prefix_size) as u32;

        // If the start is the same as the end, the hash does not exist.
        if start == end {
            return HashPrefixStr::new();
        }

        if hash_prefix_matches(
            &hash_prefix,
            prefixes,
            self.prefix_size,
            start as usize,
            end as usize,
        ) {
            hash_prefix
        } else {
            HashPrefixStr::new()
        }
    }

    /// The writer for new prefixes, created on first use.
    ///
    /// # Panics
    ///
    /// Panics if the file is readable, as the C++ `CHECK` does.
    pub fn get_or_create_writer(
        &mut self,
        buffer_size: usize,
        extension: &str,
        metric_prefix: &str,
    ) -> &mut BufferedFileWriter {
        assert!(self.file.is_none(), "GetOrCreateWriter on a readable file");
        let prefix_size = self.prefix_size;
        let store_path = &self.store_path;
        self.writer.get_or_insert_with(|| {
            Box::new(BufferedFileWriter::new(
                store_path,
                prefix_size,
                buffer_size,
                extension,
                metric_prefix,
            ))
        })
    }

    /// The extension of the writer.
    ///
    /// # Panics
    ///
    /// Panics if there is no writer.
    pub fn get_extension_for_testing(&self) -> &str {
        let Some(writer) = self.writer.as_ref() else {
            unreachable!("GetExtensionForTesting needs a writer");
        };
        writer.extension()
    }

    /// The path of the file.
    pub fn get_path(&self) -> PathBuf {
        get_path(&self.store_path, &self.extension)
    }
}

/// The state that all hash prefix containers share.
#[derive(Clone)]
pub struct HashPrefixContainerBase {
    pub store_path: PathBuf,
    pub task_runner: Rc<dyn SequencedTaskRunner>,
    pub buffer_size: usize,
}

impl HashPrefixContainerBase {
    /// `HashPrefixContainer(store_path, task_runner, buffer_size)`. A missing
    /// task runner is the runner of the current thread.
    pub fn new(
        store_path: &Path,
        task_runner: Option<Rc<dyn SequencedTaskRunner>>,
        buffer_size: usize,
    ) -> Self {
        Self {
            store_path: store_path.to_path_buf(),
            task_runner: task_runner.unwrap_or_else(current_default),
            buffer_size,
        }
    }
}

impl Drop for HashPrefixContainerBase {
    /// The destructor must run on the task runner.
    fn drop(&mut self) {
        assert!(self.task_runner.runs_tasks_in_current_sequence());
    }
}

/// `HashPrefixContainer`: the sorted hash prefixes of a store.
pub trait HashPrefixContainer {
    /// The state that all containers share.
    fn base(&self) -> &HashPrefixContainerBase;

    /// Clears the container.
    fn clear(&mut self);

    /// The data of the container, which is read-only.
    fn view(&self) -> HashPrefixMapView<'_>;

    /// Appends `prefix` to the prefixes of `size` bytes.
    fn append(&mut self, size: PrefixSize, prefix: HashPrefixesView<'_>);

    /// Writes the container to disk. Returns `None` on error. The session must
    /// be kept alive until `file_format` is committed to disk.
    fn write_to_disk(
        &mut self,
        file_format: &mut SbStoreFileFormat<'_>,
    ) -> Option<Box<dyn WriteSession>>;

    /// A hash prefix in the container that matches `full_hash`, or empty.
    fn get_matching_hash_prefix(&mut self, full_hash: &[u8]) -> HashPrefixStr;

    /// Adds the debug information about the prefixes to `prefix_sets`.
    fn get_prefix_info(&self, prefix_sets: &mut Vec<PrefixSet>);

    /// The active hash prefix file paths of the container.
    fn get_paths(&self) -> Vec<PathBuf>;
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::get_path;

    #[test]
    fn get_path_follows_add_extension() {
        assert_eq!(
            get_path(Path::new("/p/store"), "4_1"),
            PathBuf::from("/p/store.4_1")
        );
        // An extension that starts with a dot is not given a second one.
        assert_eq!(
            get_path(Path::new("/p/store"), ".x"),
            PathBuf::from("/p/store.x")
        );
        // A store path that ends with a dot gets no extra dot.
        assert_eq!(
            get_path(Path::new("/p/store."), "x"),
            PathBuf::from("/p/store.x")
        );
        assert_eq!(
            get_path(Path::new("/p/store"), ""),
            PathBuf::from("/p/store")
        );
        assert_eq!(
            get_path(Path::new("/p/store"), "."),
            PathBuf::from("/p/store")
        );
        // A store path with an empty, `.` or `..` base name gives no path.
        assert_eq!(get_path(Path::new("/p/.."), "x"), PathBuf::new());
        assert_eq!(get_path(Path::new(""), "x"), PathBuf::new());
    }
}
