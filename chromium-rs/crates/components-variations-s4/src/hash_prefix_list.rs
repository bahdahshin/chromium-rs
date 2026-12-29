// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/hash_prefix_list.{h,cc}`.
//!
//! `HashPrefixList` stores the sorted hash prefixes of one prefix size in one
//! file, which is read into memory when it is initialized. The prefixes are
//! written with a [`FileInfo`] of `hash_prefix_container`.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_proto::components::safe_browsing::core::common::proto::v5_store::V5HashFile;
use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_DatabaseInfo_StoreInfo_PrefixSet as PrefixSet;
use components_safe_browsing_s1::sb_store_file_format::SbStoreFileFormat;
use components_safe_browsing_s4::sb_protocol_manager_util::{HashPrefixStr, PrefixSize};
use components_safe_browsing_s6::hash_prefix_container::{
    FileInfo, HashPrefixContainer, HashPrefixContainerBase, HashPrefixMapView, HashPrefixesView,
    WriteSession,
};
use components_safe_browsing_s6::task_runner::SequencedTaskRunner;

/// `V5ApplyUpdateResult`: the events of applying an update for a V5
/// `HashPrefixList`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum V5ApplyUpdateResult {
    /// `kUnknown`: an unknown or uninitialized state.
    Unknown = 0,
    /// `kSuccess`: the operation completed successfully.
    Success = 1,
    /// `kMmapFailure`: failed to memory-map the file or to initialize the
    /// `FileInfo`.
    MmapFailure = 2,
    /// `kFileSizeNotMultipleOfPrefixSize`: the file size is not a multiple of
    /// the prefix size.
    FileSizeNotMultipleOfPrefixSize = 3,
    /// `kChecksumMismatchFailure`: the expected checksum did not match the
    /// checksum of the hash file.
    ChecksumMismatchFailure = 4,
    /// `kRiceDecodingAdditionsFailure`: failed to decode the Rice-encoded
    /// additions.
    RiceDecodingAdditionsFailure = 5,
    /// `kRiceDecodingRemovalsFailure`: failed to decode the Rice-encoded
    /// removals.
    RiceDecodingRemovalsFailure = 6,
    /// `kAdditionsHasExistingPrefixFailure`: merging the additions failed
    /// because a prefix already existed.
    AdditionsHasExistingPrefixFailure = 7,
    /// `kRemovalsIndexTooLargeFailure`: merging the removals failed because an
    /// index was out of bounds.
    RemovalsIndexTooLargeFailure = 8,
    /// `kWriteFailure`: failed to write the store file or the hash file.
    WriteFailure = 9,
}

impl V5ApplyUpdateResult {
    /// `V5ApplyUpdateResult::kMaxValue`.
    pub const MAX_VALUE: Self = Self::WriteFailure;
}

/// `operator<<`: writes the number of the result.
impl fmt::Display for V5ApplyUpdateResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", *self as i32)
    }
}

/// `HashPrefixList::WriteSession`: a write session with nothing to keep alive.
#[derive(Debug)]
pub struct HashPrefixListWriteSession;

impl WriteSession for HashPrefixListWriteSession {}

/// `GenerateExtension`: the current time in microseconds since the Windows
/// epoch, as a decimal number. It names a new file.
fn generate_extension() -> String {
    // The Windows epoch is 1601-01-01, which is 11644473600 seconds before the
    // Unix epoch.
    const WINDOWS_EPOCH_OFFSET_MICROS: u128 = 11_644_473_600 * 1_000_000;
    let since_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_micros());
    (since_unix + WINDOWS_EPOCH_OFFSET_MICROS).to_string()
}

/// `ClearOnTaskRunner`: releases the file. It is only run as a task that
/// [`HashPrefixList::clear`] posts to the task runner, so it runs on the
/// runner's sequence.
fn clear_on_task_runner(file_info: &mut Option<FileInfo>) {
    *file_info = None;
}

/// `HashPrefixList`: the sorted hash prefixes of one prefix size, for instance
/// `["abcd", "bcde", "cdef", "gggg"]` with prefix size 4.
pub struct HashPrefixList {
    base: HashPrefixContainerBase,
    /// `prefix_size_`: the size of the prefixes of this list.
    prefix_size: PrefixSize,
    /// `file_info_`: the file of the list, created on first use.
    file_info: Option<FileInfo>,
}

impl HashPrefixList {
    /// `HashPrefixList(store_path, prefix_size, task_runner, buffer_size)`. A
    /// missing task runner is the runner of the current thread.
    pub fn new(
        store_path: &Path,
        prefix_size: PrefixSize,
        task_runner: Option<Rc<dyn SequencedTaskRunner>>,
        buffer_size: usize,
    ) -> Self {
        Self {
            base: HashPrefixContainerBase::new(store_path, task_runner, buffer_size),
            prefix_size,
            file_info: None,
        }
    }

    /// `GetFileInfo`: the file of the list, created on first use.
    fn get_file_info(&mut self) -> &mut FileInfo {
        let store_path = &self.base.store_path;
        let prefix_size = self.prefix_size;
        self.file_info
            .get_or_insert_with(|| FileInfo::new(store_path, prefix_size))
    }

    /// `GetRawView`: all the prefixes, concatenated in sorted order. Empty when
    /// the file is not readable.
    pub fn get_raw_view(&self) -> HashPrefixesView<'_> {
        match &self.file_info {
            Some(file_info) if file_info.is_readable() => file_info.get_view(),
            _ => &[],
        }
    }

    /// `IsValid`: `kMmapFailure` when the file exists but is not readable.
    pub fn is_valid(&self) -> V5ApplyUpdateResult {
        match &self.file_info {
            Some(file_info) if !file_info.is_readable() => V5ApplyUpdateResult::MmapFailure,
            _ => V5ApplyUpdateResult::Success,
        }
    }

    /// `ReadFromDisk`: opens the hash file that `file_format` describes. An
    /// empty hash file is a success, and no file is opened. The file info is
    /// created even when the file cannot be opened.
    pub fn read_from_disk(&mut self, file_format: &SbStoreFileFormat<'_>) -> V5ApplyUpdateResult {
        let hash_file = file_format.v5_file_format().list_details().hash_file();
        let file_size = hash_file.file_size();
        if file_size == 0 {
            return V5ApplyUpdateResult::Success;
        }
        // A prefix size of zero has no multiples, and the C++ divides by it.
        // Such a size is not valid, so the file is reported as not fitting it.
        let prefix_size = self.prefix_size as u64;
        if prefix_size == 0 || file_size % prefix_size != 0 {
            return V5ApplyUpdateResult::FileSizeNotMultipleOfPrefixSize;
        }
        let file_info = self.get_file_info();
        let extension = hash_file.extension();
        if extension.is_empty() {
            return V5ApplyUpdateResult::MmapFailure;
        }
        if !file_info.initialize(
            extension, file_size, /*initialize_after_write=*/ false, "V5Store",
        ) {
            return V5ApplyUpdateResult::MmapFailure;
        }
        V5ApplyUpdateResult::Success
    }

    /// `GetExtensionForTesting`: the extension of the file, which creates the
    /// file info if there is none.
    pub fn get_extension_for_testing(&mut self) -> &str {
        self.get_file_info().get_extension_for_testing()
    }
}

impl HashPrefixContainer for HashPrefixList {
    fn base(&self) -> &HashPrefixContainerBase {
        &self.base
    }

    /// `Clear`: releases the file. When the caller is not on the task runner,
    /// the file is released by a task on the runner, since the memory-mapped
    /// file must be released on the thread that created it.
    fn clear(&mut self) {
        if !self.base.task_runner.runs_tasks_in_current_sequence() {
            let mut file_info = self.file_info.take();
            self.base
                .task_runner
                .post_task(Box::new(move || clear_on_task_runner(&mut file_info)));
        } else {
            self.file_info = None;
        }
    }

    fn view(&self) -> HashPrefixMapView<'_> {
        let raw_view = self.get_raw_view();
        let mut view = BTreeMap::new();
        if !raw_view.is_empty() {
            view.insert(self.prefix_size, raw_view);
        }
        view
    }

    /// `Append`. Empty prefixes are ignored.
    ///
    /// # Panics
    ///
    /// Panics if `size` is not the prefix size of the list, as the C++
    /// `CHECK_EQ` does.
    fn append(&mut self, size: PrefixSize, prefix: HashPrefixesView<'_>) {
        if prefix.is_empty() {
            return;
        }
        assert_eq!(size, self.prefix_size);
        let buffer_size = self.base.buffer_size;
        self.get_file_info()
            .get_or_create_writer(buffer_size, &generate_extension(), "V5Store")
            .write(prefix);
    }

    fn write_to_disk(
        &mut self,
        file_format: &mut SbStoreFileFormat<'_>,
    ) -> Option<Box<dyn WriteSession>> {
        let v5_file_format = file_format.v5_file_format_mutable();
        let Some(file_info) = self.file_info.as_mut() else {
            return Some(Box::new(HashPrefixListWriteSession));
        };
        let finalized_info = file_info.finalize("V5Store")?;
        if finalized_info.file_size == 0 {
            return Some(Box::new(HashPrefixListWriteSession));
        }
        if !file_info.initialize(
            &finalized_info.extension,
            finalized_info.file_size,
            /*initialize_after_write=*/ true,
            "V5Store",
        ) {
            return None;
        }
        let hash_file = V5HashFile {
            extension: Some(finalized_info.extension),
            file_size: Some(finalized_info.file_size),
            unknown_fields: Vec::new(),
        };
        v5_file_format
            .list_details
            .get_or_insert_with(Default::default)
            .hash_file = Some(hash_file);
        Some(Box::new(HashPrefixListWriteSession))
    }

    fn get_matching_hash_prefix(&mut self, full_hash: &[u8]) -> HashPrefixStr {
        if let Some(file_info) = &self.file_info {
            let matching_prefix = file_info.matches(full_hash);
            if !matching_prefix.is_empty() {
                return matching_prefix;
            }
        }
        HashPrefixStr::new()
    }

    /// `GetPrefixInfo`: one prefix set with the size and the number of
    /// prefixes, when there is a file.
    ///
    /// # Panics
    ///
    /// Panics if the file is not readable, as the C++ `GetView()` does.
    fn get_prefix_info(&self, prefix_sets: &mut Vec<PrefixSet>) {
        if let Some(file_info) = &self.file_info {
            // A prefix size of zero has no count. The C++ divides by it.
            let count = file_info
                .get_view()
                .len()
                .checked_div(self.prefix_size)
                .unwrap_or_default();
            prefix_sets.push(PrefixSet {
                size: Some(self.prefix_size as i64),
                count: Some(count as i64),
                unknown_fields: Vec::new(),
            });
        }
    }

    /// `GetPaths`: the file, once it is readable.
    fn get_paths(&self) -> Vec<PathBuf> {
        match &self.file_info {
            Some(file_info) if file_info.is_readable() => vec![file_info.get_path()],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::fs::{self, OpenOptions};
    use std::io::Write as _;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use chromium_proto::components::safe_browsing::core::common::proto::v5_store::{
        ListDetails, V5StoreFileFormat,
    };
    use components_safe_browsing_s6::file_error::FileError;
    use components_safe_browsing_s6::hash_prefix_container::get_path;
    use components_safe_browsing_s6::hash_prefix_container::DEFAULT_BUFFER_SIZE;
    use components_safe_browsing_s6::hash_prefix_container::{FinalizedFileInfo, WriteError};
    use components_safe_browsing_s6::histograms::histograms;
    use components_safe_browsing_s6::task_runner::current_default;

    /// A directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "hash-prefix-list-{}-{}-{}",
                std::process::id(),
                nanos,
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("the temp dir can be created");
            Self(path)
        }

        /// `GetBasePath()`: the store path of the test.
        fn base(&self) -> PathBuf {
            self.0.join("HashPrefixListTest")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ignored = fs::remove_dir_all(&self.0);
        }
    }

    /// `GetPath(extension)`.
    fn path_of(base: &Path, extension: &str) -> PathBuf {
        get_path(base, extension)
    }

    /// `GetContents(extension)`.
    fn contents(base: &Path, extension: &str) -> Vec<u8> {
        fs::read(path_of(base, extension)).expect("the file can be read")
    }

    /// A v5 file format whose hash file has `extension` and `file_size`.
    fn format_with_hash_file(extension: &str, file_size: u64) -> V5StoreFileFormat {
        V5StoreFileFormat {
            list_details: Some(ListDetails {
                hash_file: Some(V5HashFile {
                    extension: Some(extension.to_owned()),
                    file_size: Some(file_size),
                    unknown_fields: Vec::new(),
                }),
                ..ListDetails::default()
            }),
            ..V5StoreFileFormat::default()
        }
    }

    /// The hash file of a written v5 file format.
    fn hash_file_of(format: &V5StoreFileFormat) -> &V5HashFile {
        format.list_details().hash_file()
    }

    /// A fake runner that is in the current sequence only when the test says
    /// so. It keeps the posted tasks until `flush_for_testing` runs them.
    struct FakeRunner {
        in_sequence: Cell<bool>,
        tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    }

    impl SequencedTaskRunner for FakeRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            self.in_sequence.get()
        }

        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push_back(task);
        }

        fn flush_for_testing(&self) {
            loop {
                let task = self.tasks.borrow_mut().pop_front();
                match task {
                    Some(task) => task(),
                    None => break,
                }
            }
        }
    }

    fn sample_of(name: &str) -> Vec<i64> {
        histograms().samples(name)
    }

    /// `-base::File::FILE_ERROR_NOT_FOUND`, which the C++ records.
    fn negated_not_found() -> i64 {
        -i64::from(FileError::NotFound.value())
    }

    #[test]
    fn write_file() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        list.append(4, b"fooo");
        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_some());
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::Success);

        for name in [
            "SafeBrowsing.V5StoreWriteError",
            "SafeBrowsing.V5StoreFileOpenError",
            "SafeBrowsing.V5StoreFileWriteError",
            "SafeBrowsing.SBStoreWriteError",
            "SafeBrowsing.SBStoreFileOpenError",
            "SafeBrowsing.SBStoreFileWriteError",
        ] {
            assert_eq!(histograms().total(name), 0, "{name}");
        }
        assert!(file_format.list_details.is_some());
        assert!(file_format.list_details().has_hash_file());
        let extension = hash_file_of(&file_format).extension().to_owned();
        assert_eq!(contents(&base, &extension), b"fooo");
        let view = list.view();
        assert_eq!(view.len(), 1);
        assert_eq!(view.get(&4), Some(&&b"fooo"[..]));
    }

    #[test]
    fn failed_write() {
        let dir = TempDir::new();
        let base = dir.base().join("bad_dir").join("some.store");
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        list.append(4, b"foo");
        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_none());
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::MmapFailure);
        let write_error = WriteError::FileWriteError as i64;
        assert_eq!(
            sample_of("SafeBrowsing.V5StoreWriteError"),
            vec![write_error]
        );
        assert_eq!(
            sample_of("SafeBrowsing.V5StoreFileOpenError"),
            vec![negated_not_found()]
        );
        assert_eq!(
            sample_of("SafeBrowsing.SBStoreWriteError"),
            vec![write_error]
        );
        assert_eq!(
            sample_of("SafeBrowsing.SBStoreFileOpenError"),
            vec![negated_not_found()]
        );
    }

    #[test]
    fn buffers_writes() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, Some(current_default()), 4);
        list.append(4, b"fooo");
        let extension = list.get_extension_for_testing().to_owned();
        assert_eq!(contents(&base, &extension), b"");
        list.append(4, b"barr");
        assert_eq!(contents(&base, &extension), b"fooo");
        list.append(4, b"somemore");
        assert_eq!(contents(&base, &extension), b"fooobarrsomemore");
        list.append(4, b"last");
        assert_eq!(contents(&base, &extension), b"fooobarrsomemore");

        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_some());
        assert!(file_format.list_details().has_hash_file());
        let written = hash_file_of(&file_format).extension().to_owned();
        assert_eq!(contents(&base, &written), b"fooobarrsomemorelast");
    }

    #[test]
    fn read_file() {
        let dir = TempDir::new();
        let base = dir.base();
        fs::write(path_of(&base, "foo"), b"fooo").expect("write");
        let file_format = format_with_hash_file("foo", 4);
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        let mut copy = file_format.clone();
        let sb_file_format = SbStoreFileFormat::from_v5(&mut copy);
        assert_eq!(
            list.read_from_disk(&sb_file_format),
            V5ApplyUpdateResult::Success
        );
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::Success);
        let view = list.view();
        assert_eq!(view.len(), 1);
        assert_eq!(view.get(&4), Some(&&b"fooo"[..]));
    }

    #[test]
    fn read_file_invalid() {
        // No file has been created.
        let dir = TempDir::new();
        let base = dir.base();
        let file_format = format_with_hash_file("foo", 4);
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        let mut copy = file_format.clone();
        let sb_file_format = SbStoreFileFormat::from_v5(&mut copy);
        assert_eq!(
            list.read_from_disk(&sb_file_format),
            V5ApplyUpdateResult::MmapFailure
        );
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::MmapFailure);
    }

    #[test]
    fn read_file_wrong_size() {
        let dir = TempDir::new();
        let base = dir.base();
        fs::write(path_of(&base, "foo"), b"").expect("write");
        let file_format = format_with_hash_file("foo", 4);
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        let mut copy = file_format.clone();
        let sb_file_format = SbStoreFileFormat::from_v5(&mut copy);
        assert_eq!(
            list.read_from_disk(&sb_file_format),
            V5ApplyUpdateResult::MmapFailure
        );
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::MmapFailure);
    }

    #[test]
    fn read_file_invalid_size() {
        // The file size must be a multiple of the prefix size.
        let dir = TempDir::new();
        let base = dir.base();
        fs::write(path_of(&base, "foo"), b"foo").expect("write");
        let file_format = format_with_hash_file("foo", 3);
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        let mut copy = file_format.clone();
        let sb_file_format = SbStoreFileFormat::from_v5(&mut copy);
        assert_eq!(
            list.read_from_disk(&sb_file_format),
            V5ApplyUpdateResult::FileSizeNotMultipleOfPrefixSize
        );
    }

    #[test]
    fn write_and_read_file() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        list.append(4, b"fooo");
        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_some());
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::Success);

        let mut list_read = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        let sb_file_format_read = SbStoreFileFormat::from_v5(&mut file_format);
        assert_eq!(
            list_read.read_from_disk(&sb_file_format_read),
            V5ApplyUpdateResult::Success
        );
        assert_eq!(list_read.is_valid(), V5ApplyUpdateResult::Success);
        let view = list_read.view();
        assert_eq!(view.len(), 1);
        assert_eq!(view.get(&4), Some(&&b"fooo"[..]));
    }

    #[test]
    fn clearing_list_before_write_deletes_file() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, Some(current_default()), 1);
        list.append(4, b"foo");
        let extension = list.get_extension_for_testing().to_owned();
        assert_eq!(contents(&base, &extension), b"foo");
        assert!(path_of(&base, &extension).exists());
        list.clear();
        assert!(!path_of(&base, &extension).exists());
    }

    /// The C++ test clears the list from another thread, which posts the
    /// release to the database thread. Here the caller is not in the runner's
    /// sequence, so the release waits for the runner to flush.
    #[test]
    fn clear_list_on_separate_thread() {
        let dir = TempDir::new();
        let base = dir.base();
        let runner = Rc::new(FakeRunner {
            in_sequence: Cell::new(true),
            tasks: RefCell::new(VecDeque::new()),
        });
        let db_runner: Rc<dyn SequencedTaskRunner> = runner.clone();
        let mut list = HashPrefixList::new(&base, 4, Some(db_runner), 1);
        list.append(4, b"foo");
        let extension = list.get_extension_for_testing().to_owned();
        assert_eq!(contents(&base, &extension), b"foo");
        assert!(path_of(&base, &extension).exists());

        // Clear from a caller that is not on the database sequence.
        runner.in_sequence.set(false);
        list.clear();
        runner.in_sequence.set(true);
        assert!(path_of(&base, &extension).exists());

        // The database sequence releases the file.
        runner.flush_for_testing();
        assert!(!path_of(&base, &extension).exists());
    }

    #[test]
    fn get_matching_hash_prefix() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        list.append(4, b"abcd");
        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_some());
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::Success);
        assert!(file_format.list_details().has_hash_file());
        assert_eq!(list.get_matching_hash_prefix(b"abcd"), b"abcd");
        assert_eq!(list.get_matching_hash_prefix(b"abcdfoobar"), b"abcd");
        assert_eq!(list.get_matching_hash_prefix(b"blah"), b"");
    }

    #[test]
    fn valid_after_write() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        list.append(4, b"fooo");
        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_some());
        let view = list.view();
        assert_eq!(view.len(), 1);
        assert_eq!(view.get(&4), Some(&&b"fooo"[..]));
    }

    #[test]
    fn extension_format() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        list.append(4, b"fooo");
        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_some());
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::Success);
        assert!(file_format.list_details().has_hash_file());
        let extension = hash_file_of(&file_format).extension();
        assert!(extension.parse::<u64>().is_ok(), "{extension}");
    }

    #[test]
    fn get_prefix_info() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        let mut prefix_sets = Vec::new();
        list.get_prefix_info(&mut prefix_sets);
        assert_eq!(prefix_sets.len(), 0);
        list.append(4, b"fooo");
        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_some());
        list.get_prefix_info(&mut prefix_sets);
        assert_eq!(prefix_sets.len(), 1);
        assert_eq!(prefix_sets[0].size, Some(4));
        assert_eq!(prefix_sets[0].count, Some(1));
    }

    #[test]
    fn file_info_file_not_found() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut file_info = FileInfo::new(&base, 4);
        file_info
            .get_or_create_writer(4, "ext", "V5Store")
            .write(b"fooo");
        let finalized: FinalizedFileInfo = file_info.finalize("V5Store").expect("finalized");
        let path = path_of(&base, &finalized.extension);
        assert!(path.exists());
        fs::remove_file(&path).expect("remove");
        assert!(!file_info.initialize(
            &finalized.extension,
            finalized.file_size,
            /*initialize_after_write=*/ true,
            "V5Store"
        ));
        assert_eq!(
            sample_of("SafeBrowsing.V5StoreWriteError"),
            vec![WriteError::FileNotFound as i64]
        );
        assert_eq!(
            sample_of("SafeBrowsing.SBStoreWriteError"),
            vec![WriteError::FileNotFound as i64]
        );
    }

    #[test]
    fn file_info_file_size_mismatch() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut file_info = FileInfo::new(&base, 4);
        file_info
            .get_or_create_writer(4, "ext", "V5Store")
            .write(b"fooo");
        let finalized = file_info.finalize("V5Store").expect("finalized");
        let path = path_of(&base, &finalized.extension);
        let mut file = OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("open for append");
        file.write_all(b"bar").expect("append");
        drop(file);
        assert!(!file_info.initialize(
            &finalized.extension,
            finalized.file_size,
            /*initialize_after_write=*/ true,
            "V5Store"
        ));
        assert_eq!(
            sample_of("SafeBrowsing.V5StoreWriteError"),
            vec![WriteError::FileSizeMismatch as i64]
        );
        assert_eq!(
            sample_of("SafeBrowsing.SBStoreWriteError"),
            vec![WriteError::FileSizeMismatch as i64]
        );
    }

    #[test]
    fn write_invalid_total_size() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        list.append(4, b"foo"); // Size 3, prefix size 4.
        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_none());
        assert_eq!(
            sample_of("SafeBrowsing.V5StoreWriteError"),
            vec![WriteError::InvalidTotalSize as i64]
        );
        assert_eq!(
            sample_of("SafeBrowsing.SBStoreWriteError"),
            vec![WriteError::InvalidTotalSize as i64]
        );
    }

    #[test]
    fn read_file_empty_extension() {
        let dir = TempDir::new();
        let base = dir.base();
        let file_format = format_with_hash_file("", 4);
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        let mut copy = file_format.clone();
        let sb_file_format = SbStoreFileFormat::from_v5(&mut copy);
        assert_eq!(
            list.read_from_disk(&sb_file_format),
            V5ApplyUpdateResult::MmapFailure
        );
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::MmapFailure);
    }

    #[test]
    fn read_file_empty_extension_file_exists() {
        // A file at the base path, with no extension.
        let dir = TempDir::new();
        let base = dir.base();
        fs::write(&base, b"fooo").expect("write");
        let file_format = format_with_hash_file("", 4);
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        let mut copy = file_format.clone();
        let sb_file_format = SbStoreFileFormat::from_v5(&mut copy);
        // It fails even if the file exists, because an empty extension is not
        // allowed.
        assert_eq!(
            list.read_from_disk(&sb_file_format),
            V5ApplyUpdateResult::MmapFailure
        );
        assert_eq!(list.is_valid(), V5ApplyUpdateResult::MmapFailure);
        assert!(list.view().is_empty());
    }

    #[test]
    fn get_paths() {
        let dir = TempDir::new();
        let base = dir.base();
        let mut list = HashPrefixList::new(&base, 4, None, DEFAULT_BUFFER_SIZE);
        // Before any prefixes are added, there are no paths.
        assert!(list.get_paths().is_empty());
        list.append(4, b"fooo");
        // Before the write, the file is created but not readable.
        assert!(list.get_paths().is_empty());
        let mut file_format = V5StoreFileFormat::default();
        let mut sb_file_format = SbStoreFileFormat::from_v5(&mut file_format);
        assert!(list.write_to_disk(&mut sb_file_format).is_some());
        // After the write, the file is readable.
        let extension = hash_file_of(&file_format).extension().to_owned();
        assert_eq!(list.get_paths(), vec![path_of(&base, &extension)]);
    }

    #[test]
    fn result_values_match_the_log_numbers() {
        assert_eq!(V5ApplyUpdateResult::Unknown as i32, 0);
        assert_eq!(V5ApplyUpdateResult::WriteFailure as i32, 9);
        assert_eq!(
            V5ApplyUpdateResult::MAX_VALUE,
            V5ApplyUpdateResult::WriteFailure
        );
        assert_eq!(V5ApplyUpdateResult::Success.to_string(), "1");
    }
}
