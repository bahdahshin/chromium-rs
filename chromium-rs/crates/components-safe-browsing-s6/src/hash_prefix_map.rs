// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The hash prefixes of a V4 store, one file for each prefix size.
//!
//! Port of `components/safe_browsing/core/browser/db/hash_prefix_map.{h,cc}`.
//!
//! The C++ keeps the map in an `unordered_map`. Here it is a `BTreeMap`, so
//! the files are written in order of prefix size.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_proto::components::safe_browsing::core::browser::db::v4_store::HashFile;
use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_DatabaseInfo_StoreInfo_PrefixSet as PrefixSet;
use components_safe_browsing_s1::sb_store_file_format::SbStoreFileFormat;
use components_safe_browsing_s4::sb_protocol_manager_util::{HashPrefixStr, PrefixSize};

use crate::hash_prefix_container::{
    FileInfo, FinalizedFileInfo, HashPrefixContainer, HashPrefixContainerBase, HashPrefixMapView,
    HashPrefixesView, WriteSession,
};
use crate::task_runner::SequencedTaskRunner;

/// `ApplyUpdateResult`: the events of applying an update from the server. The
/// values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ApplyUpdateResult {
    /// No errors.
    ApplyUpdateSuccess = 0,
    /// Reserved for errors in parsing this enum.
    UnexpectedApplyUpdateFailure = 1,
    /// Prefix size smaller than 4, the lowest expected.
    PrefixSizeTooSmallFailure = 2,
    /// Prefix size larger than 32, the length of a full SHA256 hash.
    PrefixSizeTooLargeFailure = 3,
    /// The number of bytes in the additions is not a multiple of the prefix size.
    AdditionsSizeUnexpectedFailure = 4,
    /// The update contains a prefix that is already in the map.
    AdditionsHasExistingPrefixFailure = 5,
    /// The server sent a response type that the client did not expect.
    UnexpectedResponseTypeFailure = 6,
    /// One or more removal indices are greater than the number of prefixes.
    RemovalsIndexTooLargeFailure = 7,
    /// Failed to decode the Rice-encoded additions or removals.
    RiceDecodingFailure = 8,
    /// A compression type other than RAW and RICE for the additions.
    UnexpectedCompressionTypeAdditionsFailure = 9,
    /// A compression type other than RAW and RICE for the removals.
    UnexpectedCompressionTypeRemovalsFailure = 10,
    /// The state of the store does not match the checksum from the server.
    ChecksumMismatchFailure = 11,
    /// Mapping the file failed.
    MmapFailure = 12,
    /// The hash prefixes were not sorted when read from disk.
    ReadFailureNotSorted = 13,
    /// One or more removal indices are negative.
    RemovalsIndexNegativeFailure = 14,
}

/// `APPLY_UPDATE_RESULT_MAX`: the number of values of [`ApplyUpdateResult`].
pub const APPLY_UPDATE_RESULT_MAX: i32 = 15;

/// `kMaxStoreSizeBytes`: a sanity limit on the size of a store file. The
/// maximum store file size is about 6 MB.
pub const MAX_STORE_SIZE_BYTES: usize = 50 * 1000 * 1000;

/// `GenerateExtension`: a unique extension for a file of `size` prefixes,
/// `{size}_{microseconds since the Windows epoch}`.
fn generate_extension(size: PrefixSize) -> String {
    // The Windows epoch is 1601-01-01, which is 11644473600 seconds before the
    // Unix epoch.
    const WINDOWS_EPOCH_OFFSET_MICROS: u128 = 11_644_473_600 * 1_000_000;
    let since_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_micros());
    let micros = since_unix + WINDOWS_EPOCH_OFFSET_MICROS;
    format!("{size}_{micros}")
}

/// `HashPrefixMap::ClearOnTaskRunner`. The map is destroyed on the task runner,
/// since the files must be released on the thread that created them.
fn clear_on_task_runner(map: &mut BTreeMap<PrefixSize, FileInfo>) {
    map.clear();
}

/// `HashPrefixMapWriteSession`: a write session with nothing to keep alive.
#[derive(Debug)]
pub struct HashPrefixMapWriteSession;

impl WriteSession for HashPrefixMapWriteSession {}

/// `HashPrefixMap`: stores the sorted hash prefixes by size. For instance,
/// `{4: ["abcd", "bcde", "cdef", "gggg"], 5: ["fffff"]}`. Each prefix size has
/// its own file, which is read into memory on initialization.
pub struct HashPrefixMap {
    base: HashPrefixContainerBase,
    map: BTreeMap<PrefixSize, FileInfo>,
}

impl HashPrefixMap {
    /// Creates an empty map for the store at `store_path`.
    pub fn new(
        store_path: &Path,
        task_runner: Option<Rc<dyn SequencedTaskRunner>>,
        buffer_size: usize,
    ) -> Self {
        Self {
            base: HashPrefixContainerBase::new(store_path, task_runner, buffer_size),
            map: BTreeMap::new(),
        }
    }

    /// `ReadFromDisk`: reads the files that `file_format` lists.
    pub fn read_from_disk(&mut self, file_format: &SbStoreFileFormat<'_>) -> ApplyUpdateResult {
        let v4_file_format = file_format.v4_file_format();
        debug_assert!(v4_file_format.list_update_response().additions.is_empty());
        for hash_file in &v4_file_format.hash_files {
            let prefix_size = hash_file.prefix_size() as usize;
            let file_size = hash_file.file_size();
            if prefix_size == 0 || file_size % prefix_size as u64 != 0 {
                return ApplyUpdateResult::AdditionsSizeUnexpectedFailure;
            }

            let file_info = self.get_file_info(prefix_size);
            if !file_info.initialize(hash_file.extension(), file_size, false, "V4Store") {
                return ApplyUpdateResult::MmapFailure;
            }
        }
        ApplyUpdateResult::ApplyUpdateSuccess
    }

    /// `IsValid`: whether every file is readable.
    pub fn is_valid(&self) -> ApplyUpdateResult {
        for file_info in self.map.values() {
            if !file_info.is_readable() {
                return ApplyUpdateResult::MmapFailure;
            }
        }
        ApplyUpdateResult::ApplyUpdateSuccess
    }

    /// `ClearAndWaitForTesting`: clears the map, and waits until the task runner
    /// has run the posted work.
    pub fn clear_and_wait_for_testing(&mut self) {
        self.clear();
        self.base.task_runner.flush_for_testing();
    }

    /// `GetExtensionForTesting`: the extension of the writer of `size`.
    pub fn get_extension_for_testing(&mut self, size: PrefixSize) -> &str {
        self.get_file_info(size).get_extension_for_testing()
    }

    /// `GetFileInfo`: the file of `size`, created on first use.
    fn get_file_info(&mut self, size: PrefixSize) -> &mut FileInfo {
        let store_path = &self.base.store_path;
        self.map
            .entry(size)
            .or_insert_with(|| FileInfo::new(store_path, size))
    }
}

impl Drop for HashPrefixMap {
    fn drop(&mut self) {
        debug_assert!(self.base.task_runner.runs_tasks_in_current_sequence());
    }
}

impl HashPrefixContainer for HashPrefixMap {
    fn base(&self) -> &HashPrefixContainerBase {
        &self.base
    }

    fn clear(&mut self) {
        if !self.base.task_runner.runs_tasks_in_current_sequence() {
            // The map is moved out now and cleared on the task runner, where
            // the memory-mapped files must be released.
            let mut map = std::mem::take(&mut self.map);
            self.base
                .task_runner
                .post_task(Box::new(move || clear_on_task_runner(&mut map)));
        } else {
            self.map.clear();
        }
    }

    fn view(&self) -> HashPrefixMapView<'_> {
        self.map
            .iter()
            .filter(|(_, file_info)| file_info.is_readable())
            .map(|(size, file_info)| (*size, file_info.get_view()))
            .collect()
    }

    fn append(&mut self, size: PrefixSize, prefix: HashPrefixesView<'_>) {
        if prefix.is_empty() {
            return;
        }

        let buffer_size = self.base.buffer_size;
        self.get_file_info(size)
            .get_or_create_writer(buffer_size, &generate_extension(size), "V4Store")
            .write(prefix);
    }

    /// `WriteToDisk`: finishes the files, and lists them in the V4 file format.
    /// Returns `None` if a file cannot be finished or read back.
    fn write_to_disk(
        &mut self,
        file_format: &mut SbStoreFileFormat<'_>,
    ) -> Option<Box<dyn WriteSession>> {
        let v4_file_format = file_format.v4_file_format_mutable();
        for (size, file_info) in self.map.iter_mut() {
            let FinalizedFileInfo {
                extension,
                file_size,
            } = file_info.finalize("V4Store")?;

            if file_size == 0 {
                continue;
            }

            if !file_info.initialize(&extension, file_size, true, "V4Store") {
                return None;
            }

            let hash_file = HashFile {
                prefix_size: Some(*size as i32),
                file_size: Some(file_size),
                extension: Some(extension),
                unknown_fields: Vec::new(),
            };
            v4_file_format.hash_files.push(hash_file);
        }
        Some(Box::new(HashPrefixMapWriteSession))
    }

    fn get_matching_hash_prefix(&mut self, full_hash: &[u8]) -> HashPrefixStr {
        for file_info in self.map.values() {
            let matching_prefix = file_info.matches(full_hash);
            if !matching_prefix.is_empty() {
                return matching_prefix;
            }
        }
        HashPrefixStr::new()
    }

    /// `GetPrefixInfo`: the size and the count of the prefixes of each file.
    ///
    /// # Panics
    ///
    /// Panics if a file is not readable, as the C++ `CHECK` does.
    fn get_prefix_info(&self, prefix_sets: &mut Vec<PrefixSet>) {
        for (size, file_info) in &self.map {
            let count = file_info
                .get_view()
                .len()
                .checked_div(*size)
                .unwrap_or_default();
            prefix_sets.push(PrefixSet {
                size: Some(*size as i64),
                count: Some(count as i64),
                unknown_fields: Vec::new(),
            });
        }
    }

    fn get_paths(&self) -> Vec<PathBuf> {
        self.map
            .values()
            .filter(|file_info| file_info.is_readable())
            .map(FileInfo::get_path)
            .collect()
    }
}
