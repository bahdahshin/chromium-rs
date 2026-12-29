// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_index_file.h` and `.cc`.
//!
//! The index file is a pickle: the metadata of the index, then the entries, and
//! at the end the modification time of the cache directory. The pickle header
//! holds a CRC of the payload.
//!
//! The C++ class posts the file work to task runners. Here the same work runs
//! on the task runners that the caller gives: the cache runner, and the worker
//! runners of a [`WorkerPool`]. The UMA histograms are recorded in the
//! [`Histograms`] that the caller gives.

use std::cell::RefCell;
use std::collections::hash_map::Entry;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::time::{Time, TimeDelta};
use net_base_s4::cache_type::CacheType;
use net_disk_cache_s1::simple::simple_backend_version::{
    MIN_SIMPLE_INDEX_FILE_VERSION_SUPPORTED, SIMPLE_INDEX_FILE_VERSION, SIMPLE_VERSION,
};
use net_disk_cache_s1::simple::simple_histogram_macros::record_simple_cache_histogram;
use net_disk_cache_s5::simple_util::{crc32, get_entry_hash_key_from_hex_string};
use net_http_s4::disk_cache::{
    BackendFileOperations, BackendFileOperationsFactory, DeleteFileMode, FileError,
};
use net_http_s4::external::{OnceClosure, SequencedTaskRunner};

use crate::simple_index::{
    insert_in_entry_set, EntryMetadata, EntrySet, IndexInitMethod, IndexWriteToDiskReason,
    ENTRY_METADATA_ON_DISK_SIZE_BYTES,
};

/// `kSimpleIndexMagicNumber`.
pub const SIMPLE_INDEX_MAGIC_NUMBER: u64 = 0x656e_7465_7220_796f;

/// `base::File::FLAG_OPEN`.
const FLAG_OPEN: u32 = 1 << 0;
/// `base::File::FLAG_CREATE_ALWAYS`.
const FLAG_CREATE_ALWAYS: u32 = 1 << 3;
/// `base::File::FLAG_READ`.
const FLAG_READ: u32 = 1 << 5;
/// `base::File::FLAG_WRITE`.
const FLAG_WRITE: u32 = 1 << 6;
/// `base::File::FLAG_WIN_SHARE_DELETE`.
const FLAG_WIN_SHARE_DELETE: u32 = 1 << 15;
/// `base::File::FLAG_WIN_SEQUENTIAL_SCAN`.
const FLAG_WIN_SEQUENTIAL_SCAN: u32 = 1 << 19;

/// `kEntryFilesHashLength`.
const ENTRY_FILES_HASH_LENGTH: usize = 16;
/// `kEntryFilesSuffixLength`.
const ENTRY_FILES_SUFFIX_LENGTH: usize = 2;

/// `kMaxEntriesInIndex`: the most entries an index file may have.
const MAX_ENTRIES_IN_INDEX: u64 = 1_000_000;

/// `kMaxIndexFileSizeBytes`: the largest index file that is read. The 8 is the
/// size of the key.
const MAX_INDEX_FILE_SIZE_BYTES: i64 =
    (MAX_ENTRIES_IN_INDEX as i64) * (8 + ENTRY_METADATA_ON_DISK_SIZE_BYTES as i64);

/// `sizeof(PickleHeader)`: the payload size, then the CRC. Both are 4 bytes.
const PICKLE_HEADER_SIZE: usize = 8;

/// `SimpleIndexFile::kExtraSizeForMerge`: extra hash buckets when the entries are
/// loaded.
const EXTRA_SIZE_FOR_MERGE: usize = 512;

/// The size of an entry that is not valid, in `ProcessEntryFile`.
const PLACEHOLDER_SIZE_WHEN_INVALID: u32 = 32768;

/// `SimpleIndexFile::kIndexDirectory`.
pub const INDEX_DIRECTORY: &str = "index-dir";
/// `SimpleIndexFile::kIndexFileName`.
pub const INDEX_FILE_NAME: &str = "the-real-index";
/// `SimpleIndexFile::kTempIndexFileName`.
pub const TEMP_INDEX_FILE_NAME: &str = "temp-index";

/// The state of the index file on load, in the `IndexFileStateOnLoad` histogram.
/// Only add new values at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IndexFileState {
    Corrupt = 0,
    Stale = 1,
    Fresh = 2,
    FreshConcurrentUpdates = 3,
}

/// The quality of a restored index, in the `StaleIndexQuality` histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StaleIndexQuality {
    Ok = 0,
    MissedEntries = 1,
    ExtraEntries = 2,
    BothMissedAndExtraEntries = 3,
}

/// `SimpleIndexFile::IndexWriteResult`, in the `IndexWriteResult` histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexWriteResult {
    Success = 0,
    FailedToCreateDir = 1,
    FailedToGetFileInfo = 2,
    FailedToWritePickle = 3,
    FailedToReplaceFile = 4,
}

/// `SimpleIndexLoadResult`.
#[derive(Clone, Debug)]
pub struct SimpleIndexLoadResult {
    pub did_load: bool,
    pub entries: EntrySet,
    pub index_write_reason: IndexWriteToDiskReason,
    /// Not set by C++ until the index decides. `InitializeMethodMax` until then.
    pub init_method: IndexInitMethod,
    pub flush_required: bool,
}

impl Default for SimpleIndexLoadResult {
    fn default() -> Self {
        Self {
            did_load: false,
            entries: EntrySet::new(),
            index_write_reason: IndexWriteToDiskReason::Max,
            init_method: IndexInitMethod::InitializeMethodMax,
            flush_required: false,
        }
    }
}

impl SimpleIndexLoadResult {
    /// `Reset`. `init_method` is not changed, as in C++.
    pub fn reset(&mut self) {
        self.did_load = false;
        self.index_write_reason = IndexWriteToDiskReason::Max;
        self.flush_required = false;
        self.entries.clear();
    }
}

/// `SimpleIndexFile::IndexMetadata`: the first part of the index file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexMetadata {
    magic_number: u64,
    version: u32,
    /// The reason as it is on disk. It may not be a valid reason until
    /// [`IndexMetadata::check_index_metadata`] passes.
    reason: u32,
    entry_count: u64,
    /// Total cache storage size in bytes.
    cache_size: u64,
}

impl Default for IndexMetadata {
    /// `IndexMetadata()`: no reason, no entries, and the current version.
    fn default() -> Self {
        Self {
            magic_number: SIMPLE_INDEX_MAGIC_NUMBER,
            version: SIMPLE_INDEX_FILE_VERSION,
            reason: IndexWriteToDiskReason::Max as u32,
            entry_count: 0,
            cache_size: 0,
        }
    }
}

impl IndexMetadata {
    /// `IndexMetadata(reason, entry_count, cache_size)`.
    pub fn new(reason: IndexWriteToDiskReason, entry_count: u64, cache_size: u64) -> Self {
        Self {
            reason: reason as u32,
            entry_count,
            cache_size,
            ..Self::default()
        }
    }

    /// `reason()`.
    pub fn reason(&self) -> IndexWriteToDiskReason {
        IndexWriteToDiskReason::from_raw(self.reason)
    }

    /// `entry_count()`.
    pub fn entry_count(&self) -> u64 {
        self.entry_count
    }

    /// `app_cache_has_trailer_prefetch_size()`: from version 9 on.
    pub fn app_cache_has_trailer_prefetch_size(&self) -> bool {
        self.version >= 9
    }

    /// `Serialize`.
    pub fn serialize(&self, pickle: &mut Pickle) {
        pickle.write_u64(self.magic_number);
        pickle.write_u32(self.version);
        pickle.write_u64(self.entry_count);
        pickle.write_u64(self.cache_size);
        pickle.write_u32(self.reason);
    }

    /// `Deserialize`. Each field is read in turn, so a failed read can leave the
    /// fields before it changed, as in C++.
    pub fn deserialize(&mut self, it: &mut PickleIterator<'_>) -> bool {
        let Some(magic_number) = it.read_u64() else {
            return false;
        };
        self.magic_number = magic_number;
        let Some(version) = it.read_u32() else {
            return false;
        };
        self.version = version;
        let Some(entry_count) = it.read_u64() else {
            return false;
        };
        self.entry_count = entry_count;
        let Some(cache_size) = it.read_u64() else {
            return false;
        };
        self.cache_size = cache_size;
        let Some(reason) = it.read_u32() else {
            return false;
        };
        self.reason = reason;
        true
    }

    /// `CheckIndexMetadata`: the magic number, the number of entries, the version
    /// and the reason must be valid.
    pub fn check_index_metadata(&self) -> bool {
        if self.entry_count > MAX_ENTRIES_IN_INDEX || self.magic_number != SIMPLE_INDEX_MAGIC_NUMBER
        {
            return false;
        }
        // `version` must be between the minimum version that is upgraded and the
        // newest version.
        self.version >= MIN_SIMPLE_INDEX_FILE_VERSION_SUPPORTED
            && self.version <= SIMPLE_VERSION
            && self.reason < IndexWriteToDiskReason::Max as u32
    }
}

/// The task runner that loads the index: `ThreadPool::CreateSequencedTaskRunner`
/// with the worker traits of the backend.
pub trait WorkerPool {
    /// `CreateSequencedTaskRunner`. Each call gives a new sequence, as in C++.
    fn create_sequenced_task_runner(&self) -> Rc<dyn SequencedTaskRunner>;
}

/// `SimpleIndexFile`.
pub struct SimpleIndexFile {
    /// `cache_runner_`: the sequence of the cache, which the writes run on.
    cache_runner: Rc<dyn SequencedTaskRunner>,
    file_operations_factory: Rc<dyn BackendFileOperationsFactory>,
    worker_pool: Rc<dyn WorkerPool>,
    histograms: Histograms,
    cache_type: CacheType,
    cache_directory: PathBuf,
    index_file: PathBuf,
    temp_index_file: PathBuf,
}

/// The `UMA` value of a count or of a time. The histogram name depends on the
/// cache type.
fn record(histograms: &Histograms, uma_name: &str, cache_type: CacheType, sample: i64) {
    record_simple_cache_histogram(histograms, uma_name, cache_type, sample);
}

/// `CalculatePickleCRC`: the CRC of the payload.
fn calculate_pickle_crc(pickle: &Pickle) -> u32 {
    crc32(pickle.payload_bytes())
}

/// The CRC that the pickle header holds: the 4 bytes after the payload size.
/// `None` if the header has no room for it.
fn header_crc(pickle: &mut Pickle) -> Option<u32> {
    let bytes: [u8; 4] = pickle.extra_header_mut().get(..4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

/// `WritePickleFile`: creates `file_name`, and writes the pickle to it. If the
/// write fails the file is deleted.
fn write_pickle_file(
    file_operations: &mut dyn BackendFileOperations,
    pickle: &Pickle,
    file_name: &Path,
) -> bool {
    let mut file = file_operations.open_file(
        file_name,
        FLAG_CREATE_ALWAYS | FLAG_WRITE | FLAG_WIN_SHARE_DELETE,
    );
    if !file.is_valid() {
        return false;
    }
    let write_ok = file.write_and_check(0, &pickle.as_bytes());
    if !write_ok {
        file_operations.delete_file(file_name, DeleteFileMode::EnsureImmediateAvailability);
        return false;
    }
    true
}

/// `ProcessEntryFile`: called for each file of the cache directory, when the
/// index is rebuilt from the disk.
fn process_entry_file(
    file_operations: &mut dyn BackendFileOperations,
    cache_type: CacheType,
    entries: &mut EntrySet,
    file_path: &Path,
    last_accessed: Time,
    last_modified: Time,
    size: i64,
) {
    const ENTRY_FILES_LENGTH: usize = ENTRY_FILES_HASH_LENGTH + ENTRY_FILES_SUFFIX_LENGTH;
    let base_name: &[u8] = file_path.file_name().map_or(&[], OsStr::as_encoded_bytes);

    // Cleanup any left over doomed entries.
    if base_name.starts_with(b"todelete_") {
        file_operations.delete_file(file_path, DeleteFileMode::Default);
        return;
    }

    if base_name.len() != ENTRY_FILES_LENGTH {
        return;
    }
    let Some(hash_string) = base_name.get(..ENTRY_FILES_HASH_LENGTH) else {
        return;
    };
    let Some(hash_key) = get_entry_hash_key_from_hex_string(hash_string) else {
        // "Invalid entry hash key filename while restoring index from disk".
        return;
    };

    // On POSIX the last access time is used. It is no worse than mtime. If it
    // is null, the last modification time is used.
    let mut last_used_time = last_accessed;
    if last_used_time.is_null() {
        last_used_time = last_modified;
    }

    // `CheckedNumeric<uint32_t> total_entry_size = size`: a size that does not
    // fit in 32 bits is invalid. Such sizes are replaced with a placeholder, as
    // described in the C++ comment: the index is recovered, not trusted.
    let checked_size = u32::try_from(size).ok();

    match entries.entry(hash_key) {
        Entry::Vacant(vacant) => {
            let size_to_use = checked_size.unwrap_or(PLACEHOLDER_SIZE_WHEN_INVALID);
            let metadata = if cache_type == CacheType::AppCache {
                EntryMetadata::with_trailer_prefetch_size(0, u64::from(size_to_use))
            } else {
                EntryMetadata::with_last_used_time(last_used_time, u64::from(size_to_use))
            };
            vacant.insert(metadata);
        }
        Entry::Occupied(mut occupied) => {
            // Summing up the total size of the entry through all the *_[0-1] files.
            let total = checked_size
                .and_then(|size| u64::from(size).checked_add(occupied.get().get_entry_size()))
                .and_then(|total| u32::try_from(total).ok())
                .unwrap_or(PLACEHOLDER_SIZE_WHEN_INVALID);
            // The entry size is too large only if it does not fit the 38 bits of the
            // metadata. The total fits in 32 bits here.
            let _ = occupied.get_mut().set_entry_size(u64::from(total));
        }
    }
}

impl SimpleIndexFile {
    /// `SimpleIndexFile(cache_runner, file_operations_factory, cache_type,
    /// cache_directory)`. The index is in `cache_directory/index-dir`. The
    /// `worker_pool` makes the sequences that load the index, and `histograms`
    /// records the UMA of the index.
    pub fn new(
        cache_runner: Rc<dyn SequencedTaskRunner>,
        file_operations_factory: Rc<dyn BackendFileOperationsFactory>,
        worker_pool: Rc<dyn WorkerPool>,
        histograms: Histograms,
        cache_type: CacheType,
        cache_directory: PathBuf,
    ) -> Self {
        let index_directory = cache_directory.join(INDEX_DIRECTORY);
        let index_file = index_directory.join(INDEX_FILE_NAME);
        let temp_index_file = index_directory.join(TEMP_INDEX_FILE_NAME);
        Self {
            cache_runner,
            file_operations_factory,
            worker_pool,
            histograms,
            cache_type,
            cache_directory,
            index_file,
            temp_index_file,
        }
    }

    /// The path of the index file, `index_file_`.
    pub fn index_file(&self) -> &Path {
        &self.index_file
    }

    /// The path of the temporary index file, `temp_index_file_`.
    pub fn temp_index_file(&self) -> &Path {
        &self.temp_index_file
    }

    /// `LoadIndexEntries`. Loads the index on a worker sequence, and then runs
    /// `callback` on the cache runner. The result is put in `out_result`.
    ///
    /// The C++ reply runs on the sequence that made the call. Here it runs on
    /// the cache runner, so the caller makes the call on that sequence.
    pub fn load_index_entries(
        &self,
        cache_last_modified: Time,
        callback: OnceClosure,
        out_result: Rc<RefCell<SimpleIndexLoadResult>>,
    ) {
        let task_runner = self.worker_pool.create_sequenced_task_runner();
        let file_operations = self.file_operations_factory.create(task_runner.clone());
        let cache_type = self.cache_type;
        let cache_directory = self.cache_directory.clone();
        let index_file = self.index_file.clone();
        let histograms = self.histograms.clone();
        let reply_runner = self.cache_runner.clone();
        task_runner.post_task(Box::new(move || {
            Self::sync_load_index_entries(
                file_operations,
                cache_type,
                cache_last_modified,
                &cache_directory,
                &index_file,
                &mut out_result.borrow_mut(),
                &histograms,
            );
            // The result is released before the callback runs.
            reply_runner.post_task(callback);
        }));
    }

    /// `WriteToDisk`: writes `entry_set` on the cache runner. `callback` runs
    /// afterwards, if there is one.
    pub fn write_to_disk(
        &self,
        cache_type: CacheType,
        reason: IndexWriteToDiskReason,
        entry_set: &EntrySet,
        cache_size: u64,
        callback: Option<OnceClosure>,
    ) {
        let entry_count = u64::try_from(entry_set.len()).unwrap_or(u64::MAX);
        let index_metadata = IndexMetadata::new(reason, entry_count, cache_size);
        let pickle = Self::serialize(cache_type, &index_metadata, entry_set);
        let file_operations = self
            .file_operations_factory
            .create(self.cache_runner.clone());
        let cache_type_of_index = self.cache_type;
        let cache_directory = self.cache_directory.clone();
        let index_file = self.index_file.clone();
        let temp_index_file = self.temp_index_file.clone();
        let histograms = self.histograms.clone();
        let task = move || {
            // `SyncWriteToDisk` uses the cache type of the index, not that of the
            // call, for its histogram.
            Self::sync_write_to_disk(
                file_operations,
                cache_type_of_index,
                &cache_directory,
                &index_file,
                &temp_index_file,
                pickle,
                &histograms,
            );
        };
        match callback {
            None => self.cache_runner.post_task(Box::new(task)),
            Some(callback) => {
                let reply_runner = self.cache_runner.clone();
                self.cache_runner.post_task(Box::new(move || {
                    task();
                    reply_runner.post_task(callback);
                }));
            }
        }
    }

    /// `SerializeFinalData`: adds the modification time of the cache directory,
    /// and then the CRC of the payload to the header.
    pub fn serialize_final_data(cache_modified: Time, pickle: &mut Pickle) {
        pickle.write_i64(cache_modified.since_origin().in_micros());
        let crc = calculate_pickle_crc(pickle);
        // The CRC is the 4 bytes after the payload size, which the index pickle
        // always has.
        if let Some(bytes) = pickle.extra_header_mut().get_mut(..4) {
            bytes.copy_from_slice(&crc.to_le_bytes());
        }
    }

    /// `Serialize`: the index metadata, then each entry with its hash key.
    pub fn serialize(
        cache_type: CacheType,
        index_metadata: &IndexMetadata,
        entries: &EntrySet,
    ) -> Pickle {
        let mut pickle = Pickle::with_header_size(PICKLE_HEADER_SIZE);
        index_metadata.serialize(&mut pickle);
        for (hash, entry) in entries {
            pickle.write_u64(*hash);
            entry.serialize(cache_type, &mut pickle);
        }
        pickle
    }

    /// `Deserialize`: reads the index file `data`. The modification time of
    /// the cache directory is written to `out_cache_last_modified` if the data
    /// is loaded. `out_result.did_load` says whether it worked.
    pub fn deserialize(
        cache_type: CacheType,
        data: &[u8],
        out_cache_last_modified: &mut Time,
        out_result: &mut SimpleIndexLoadResult,
    ) {
        out_result.reset();

        // "Corrupt Simple Index File." if the header does not fit the data.
        let Some(mut pickle) = Pickle::with_data(data) else {
            return;
        };
        if pickle.size() - pickle.payload_size() != PICKLE_HEADER_SIZE {
            return;
        }

        let Some(crc_read) = header_crc(&mut pickle) else {
            return;
        };
        let crc_calculated = calculate_pickle_crc(&pickle);
        if crc_read != crc_calculated {
            return;
        }

        let mut pickle_it = pickle.iter();
        let mut index_metadata = IndexMetadata::default();
        if !index_metadata.deserialize(&mut pickle_it) {
            return;
        }
        if !index_metadata.check_index_metadata() {
            return;
        }

        let entries = &mut out_result.entries;
        // The count is from the file. It is not used to reserve more than the
        // data can hold: each entry takes at least 8 + 16 bytes.
        let bytes_per_entry = 8 + ENTRY_METADATA_ON_DISK_SIZE_BYTES;
        let most_entries_in_data = pickle_it.remaining_bytes() / bytes_per_entry;
        let reserve = usize::try_from(index_metadata.entry_count())
            .unwrap_or(usize::MAX)
            .min(most_entries_in_data);
        entries.reserve(reserve + EXTRA_SIZE_FOR_MERGE);

        let entry_count = index_metadata.entry_count();
        while u64::try_from(entries.len()).unwrap_or(u64::MAX) < entry_count {
            let Some(hash_key) = pickle_it.read_u64() else {
                entries.clear();
                return;
            };
            let mut entry_metadata = EntryMetadata::default();
            if !entry_metadata.deserialize(
                cache_type,
                &mut pickle_it,
                index_metadata.app_cache_has_trailer_prefetch_size(),
            ) {
                entries.clear();
                return;
            }
            insert_in_entry_set(hash_key, entry_metadata, entries);
        }

        let Some(cache_last_modified) = pickle_it.read_i64() else {
            entries.clear();
            return;
        };
        *out_cache_last_modified = Time::from_origin(TimeDelta::from_micros(cache_last_modified));

        out_result.index_write_reason = index_metadata.reason();
        out_result.did_load = true;
    }

    /// `SyncLoadIndexEntries`: the worker part of the load.
    fn sync_load_index_entries(
        mut file_operations: Box<dyn BackendFileOperations>,
        cache_type: CacheType,
        cache_last_modified: Time,
        cache_directory: &Path,
        index_file_path: &Path,
        out_result: &mut SimpleIndexLoadResult,
        histograms: &Histograms,
    ) {
        // Load the index and find its age.
        let mut last_cache_seen_by_index = Time::default();
        Self::sync_load_from_disk(
            file_operations.as_mut(),
            cache_type,
            index_file_path,
            &mut last_cache_seen_by_index,
            out_result,
        );

        // Consider the index loaded if it is fresh.
        let index_file_existed = file_operations.path_exists(index_file_path);
        if !out_result.did_load {
            if index_file_existed {
                record(
                    histograms,
                    "IndexFileStateOnLoad",
                    cache_type,
                    IndexFileState::Corrupt as i64,
                );
            }
        } else {
            if cache_last_modified <= last_cache_seen_by_index {
                let latest_dir_mtime = file_operations
                    .get_file_info(cache_directory)
                    .map(|info| info.last_modified)
                    .unwrap_or_default();
                let state = if Self::legacy_is_index_file_stale(
                    file_operations.as_mut(),
                    latest_dir_mtime,
                    index_file_path,
                ) {
                    IndexFileState::FreshConcurrentUpdates
                } else {
                    IndexFileState::Fresh
                };
                record(histograms, "IndexFileStateOnLoad", cache_type, state as i64);
                out_result.init_method = IndexInitMethod::InitializeMethodLoaded;
                record(
                    histograms,
                    "IndexInitializeMethod",
                    cache_type,
                    out_result.init_method as i64,
                );
                return;
            }
            record(
                histograms,
                "IndexFileStateOnLoad",
                cache_type,
                IndexFileState::Stale as i64,
            );
        }

        // Reconstruct the index by scanning the disk for entries.
        let entries_from_stale_index = std::mem::take(&mut out_result.entries);
        let start = Instant::now();
        Self::sync_restore_from_disk(
            file_operations.as_mut(),
            cache_type,
            cache_directory,
            index_file_path,
            out_result,
        );
        let elapsed_ms = i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX);
        record(histograms, "IndexRestoreTime", cache_type, elapsed_ms);

        if index_file_existed {
            out_result.init_method = IndexInitMethod::InitializeMethodRecovered;

            let missed_entry_count = out_result
                .entries
                .keys()
                .filter(|hash| !entries_from_stale_index.contains_key(hash))
                .count();
            let extra_entry_count = entries_from_stale_index
                .keys()
                .filter(|hash| !out_result.entries.contains_key(hash))
                .count();
            Self::uma_record_stale_index_quality(
                histograms,
                missed_entry_count,
                extra_entry_count,
                cache_type,
            );
        } else {
            out_result.init_method = IndexInitMethod::InitializeMethodNewCache;
            record(
                histograms,
                "IndexCreatedEntryCount",
                cache_type,
                i64::try_from(out_result.entries.len()).unwrap_or(i64::MAX),
            );
        }
        record(
            histograms,
            "IndexInitializeMethod",
            cache_type,
            out_result.init_method as i64,
        );
    }

    /// `UmaRecordStaleIndexQuality`.
    fn uma_record_stale_index_quality(
        histograms: &Histograms,
        missed_entry_count: usize,
        extra_entry_count: usize,
        cache_type: CacheType,
    ) {
        let missed = i64::try_from(missed_entry_count).unwrap_or(i64::MAX);
        let extra = i64::try_from(extra_entry_count).unwrap_or(i64::MAX);
        record(histograms, "StaleIndexMissedEntryCount", cache_type, missed);
        record(histograms, "StaleIndexExtraEntryCount", cache_type, extra);

        let quality = match (missed_entry_count > 0, extra_entry_count > 0) {
            (true, true) => StaleIndexQuality::BothMissedAndExtraEntries,
            (true, false) => StaleIndexQuality::MissedEntries,
            (false, true) => StaleIndexQuality::ExtraEntries,
            (false, false) => StaleIndexQuality::Ok,
        };
        record(histograms, "StaleIndexQuality", cache_type, quality as i64);
    }

    /// `SyncLoadFromDisk`: reads and checks the index file. A file that is too
    /// large or cannot be read, or that is corrupt, is deleted.
    fn sync_load_from_disk(
        file_operations: &mut dyn BackendFileOperations,
        cache_type: CacheType,
        index_filename: &Path,
        out_last_cache_seen_by_index: &mut Time,
        out_result: &mut SimpleIndexLoadResult,
    ) {
        out_result.reset();

        let mut file = file_operations.open_file(
            index_filename,
            FLAG_OPEN | FLAG_READ | FLAG_WIN_SHARE_DELETE | FLAG_WIN_SEQUENTIAL_SCAN,
        );
        if !file.is_valid() {
            return;
        }

        // Sanity-check the length. A corrupt 10 GiB file must not be read.
        let file_length = file.get_length();
        if !(0..=MAX_INDEX_FILE_SIZE_BYTES).contains(&file_length) {
            file_operations
                .delete_file(index_filename, DeleteFileMode::EnsureImmediateAvailability);
            return;
        }

        // The size is the size of the file, which is already limited above.
        let Ok(length) = usize::try_from(file_length) else {
            return;
        };
        let mut buffer = vec![0u8; length];
        let read_ok = file.read_and_check(0, &mut buffer);
        if !read_ok {
            file_operations
                .delete_file(index_filename, DeleteFileMode::EnsureImmediateAvailability);
            return;
        }

        Self::deserialize(
            cache_type,
            &buffer,
            out_last_cache_seen_by_index,
            out_result,
        );

        if !out_result.did_load {
            file_operations
                .delete_file(index_filename, DeleteFileMode::EnsureImmediateAvailability);
        }
    }

    /// `SyncWriteToDiskInternal`: writes the index file atomically, and returns
    /// the result.
    fn sync_write_to_disk_internal(
        file_operations: &mut dyn BackendFileOperations,
        cache_directory: &Path,
        index_filename: &Path,
        temp_index_filename: &Path,
        pickle: &mut Pickle,
    ) -> IndexWriteResult {
        debug_assert_eq!(index_filename.parent(), temp_index_filename.parent());
        let index_file_directory = temp_index_filename.parent().unwrap_or(Path::new(""));
        if !file_operations.directory_exists(index_file_directory)
            && !file_operations.create_directory(index_file_directory)
        {
            // "Could not create a directory to hold the index file".
            return IndexWriteResult::FailedToCreateDir;
        }

        // The index holds the entries that are newly created, so it is written
        // with the modification time of the cache directory. A stale index is
        // not detected here, as in C++.
        let Some(file_info) = file_operations.get_file_info(cache_directory) else {
            // "Could not obtain information about cache age".
            return IndexWriteResult::FailedToGetFileInfo;
        };
        Self::serialize_final_data(file_info.last_modified, pickle);
        if !write_pickle_file(file_operations, pickle, temp_index_filename) {
            // "Failed to write the temporary index file".
            return IndexWriteResult::FailedToWritePickle;
        }

        // Atomically rename the temporary index file to become the real one.
        let mut error = FileError::default();
        if !file_operations.replace_file(temp_index_filename, index_filename, &mut error) {
            return IndexWriteResult::FailedToReplaceFile;
        }
        IndexWriteResult::Success
    }

    /// `SyncWriteToDisk`: the write, and its UMA.
    fn sync_write_to_disk(
        mut file_operations: Box<dyn BackendFileOperations>,
        cache_type: CacheType,
        cache_directory: &Path,
        index_filename: &Path,
        temp_index_filename: &Path,
        mut pickle: Pickle,
        histograms: &Histograms,
    ) {
        let result = Self::sync_write_to_disk_internal(
            file_operations.as_mut(),
            cache_directory,
            index_filename,
            temp_index_filename,
            &mut pickle,
        );
        record(histograms, "IndexWriteResult", cache_type, result as i64);
    }

    /// `SyncRestoreFromDisk`: scans the cache directory for entries, and
    /// writes the index afterwards, through the flush the caller does.
    fn sync_restore_from_disk(
        file_operations: &mut dyn BackendFileOperations,
        cache_type: CacheType,
        cache_directory: &Path,
        index_file_path: &Path,
        out_result: &mut SimpleIndexLoadResult,
    ) {
        // "Simple Cache Index is being restored from disk."
        file_operations.delete_file(index_file_path, DeleteFileMode::EnsureImmediateAvailability);
        out_result.reset();

        let mut enumerator = file_operations.enumerate_files(cache_directory);
        while let Some(entry) = enumerator.next() {
            process_entry_file(
                file_operations,
                cache_type,
                &mut out_result.entries,
                &entry.path,
                entry.last_accessed,
                entry.last_modified,
                entry.size,
            );
        }
        if enumerator.has_error() {
            // "Could not reconstruct index from disk".
            return;
        }
        out_result.did_load = true;
        // When restoring from disk the merged index is written to disk right
        // away, so the next start may not restore again.
        out_result.flush_required = true;
    }

    /// `LegacyIsIndexFileStale`: whether the index file is older than the cache
    /// directory. Used only for a histogram.
    pub fn legacy_is_index_file_stale(
        file_operations: &mut dyn BackendFileOperations,
        cache_last_modified: Time,
        index_file_path: &Path,
    ) -> bool {
        match file_operations.get_file_info(index_file_path) {
            Some(info) => info.last_modified < cache_last_modified,
            None => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Clock, TestClock};
    use net_disk_cache_s1::basic_cache_file::BasicCacheFile;
    use net_disk_cache_s1::cache_util::cleanup_directory_sync;
    use net_disk_cache_s5::simple_file_enumerator::SimpleFileEnumerator;
    use net_http_s4::cache_file::CacheFile;
    use net_http_s4::disk_cache::{
        FileEnumerationEntry, FileInfo, FileSystem,
        SimpleFileEnumerator as SimpleFileEnumeratorTrait, TrivialFileOperationsFactory,
    };
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, SystemTime};

    /// The `SequencedTaskRunner` of the tests: runs each task when it is posted.
    struct InlineRunner;

    impl SequencedTaskRunner for InlineRunner {
        fn post_task(&self, task: OnceClosure) {
            task();
        }
    }

    /// The `WorkerPool` of the tests, with inline sequences.
    struct InlineWorkerPool;

    impl WorkerPool for InlineWorkerPool {
        fn create_sequenced_task_runner(&self) -> Rc<dyn SequencedTaskRunner> {
            Rc::new(InlineRunner)
        }
    }

    /// The file system of the tests, over the real one.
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
            if flags & FLAG_CREATE_ALWAYS != 0 {
                options.create(true).truncate(true);
            }
            Box::new(BasicCacheFile::new(options.open(path)))
        }

        fn delete_file(&self, path: &Path) -> bool {
            net_disk_cache_s5::simple_util::simple_cache_delete_file(path)
        }

        fn simple_cache_delete_file(&self, path: &Path) -> bool {
            net_disk_cache_s5::simple_util::simple_cache_delete_file(path)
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
            let metadata = std::fs::metadata(path).ok()?;
            Some(FileInfo {
                size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
                is_directory: metadata.is_dir(),
                is_symbolic_link: false,
                last_modified: system_time_to_time(metadata.modified().ok()?),
                last_accessed: system_time_to_time(
                    metadata.accessed().unwrap_or(SystemTime::UNIX_EPOCH),
                ),
                creation_time: Time::default(),
            })
        }

        fn enumerate_files(&self, path: &Path) -> Box<dyn SimpleFileEnumeratorTrait> {
            Box::new(Listing(SimpleFileEnumerator::new(path)))
        }

        fn cleanup_directory(&self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
            callback(cleanup_directory_sync(&InlineRunner, path));
        }
    }

    /// Adapts the enumerator of `net_disk_cache_s5` to the trait of the disk cache.
    struct Listing(SimpleFileEnumerator);

    impl SimpleFileEnumeratorTrait for Listing {
        fn next(&mut self) -> Option<FileEnumerationEntry> {
            Iterator::next(&mut self.0)
        }

        fn has_error(&self) -> bool {
            self.0.has_error()
        }
    }

    fn system_time_to_time(time: SystemTime) -> Time {
        match time.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(since) => {
                Time::UNIX_EPOCH
                    + TimeDelta::from_micros(i64::try_from(since.as_micros()).unwrap_or(i64::MAX))
            }
            Err(_) => Time::UNIX_EPOCH,
        }
    }

    fn time_to_system_time(time: Time) -> SystemTime {
        let micros = (time - Time::UNIX_EPOCH).in_micros();
        if micros >= 0 {
            SystemTime::UNIX_EPOCH + Duration::from_micros(micros.unsigned_abs())
        } else {
            SystemTime::UNIX_EPOCH - Duration::from_micros(micros.unsigned_abs())
        }
    }

    /// A `TrivialFileOperations` over the real file system, which runs its callbacks at once.
    fn trivial_file_operations() -> Box<dyn BackendFileOperations> {
        TrivialFileOperationsFactory::new(Rc::new(OsFileSystem)).create(Rc::new(InlineRunner))
    }

    /// `Time::Now()` of the tests, as a fixed time that is not null.
    fn now() -> Time {
        TestClock::default().now()
    }

    /// A temporary directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let nanos = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            let name = format!(
                "simple_index_file_{}_{}_{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed),
                nanos
            );
            let path = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// `WrappedSimpleIndexFile`: the index file of a cache directory, with the
    /// test's file operations.
    fn index_file_for(cache_directory: &Path) -> SimpleIndexFile {
        SimpleIndexFile::new(
            Rc::new(InlineRunner),
            Rc::new(TrivialFileOperationsFactory::new(Rc::new(OsFileSystem))),
            Rc::new(InlineWorkerPool),
            Histograms::default(),
            CacheType::DiskCache,
            cache_directory.to_path_buf(),
        )
    }

    /// `CreateIndexFileDirectory`.
    fn create_index_file_directory(index: &SimpleIndexFile) {
        let parent = index.index_file().parent().expect("index directory");
        std::fs::create_dir_all(parent).expect("create index directory");
    }

    /// `V8IndexMetadataForTest`: the version 8 metadata, which is not written by C++ any more.
    fn v8_metadata(entry_count: u64, cache_size: u64) -> IndexMetadata {
        let mut metadata =
            IndexMetadata::new(IndexWriteToDiskReason::Shutdown, entry_count, cache_size);
        metadata.version = 8;
        metadata
    }

    fn compare_two_entry_metadata(a: &EntryMetadata, b: &EntryMetadata) -> bool {
        a.raw_time_for_sorting() == b.raw_time_for_sorting()
            && a.get_entry_size() == b.get_entry_size()
            && a.get_in_memory_data() == b.get_in_memory_data()
    }

    fn compare_two_app_cache_entry_metadata(a: &EntryMetadata, b: &EntryMetadata) -> bool {
        a.get_trailer_prefetch_size() == b.get_trailer_prefetch_size()
            && a.get_entry_size() == b.get_entry_size()
            && a.get_in_memory_data() == b.get_in_memory_data()
    }

    /// `IndexMetadataTest.Basics`.
    #[test]
    fn index_metadata_basics() {
        let mut index_metadata = IndexMetadata::default();
        assert_eq!(SIMPLE_INDEX_MAGIC_NUMBER, index_metadata.magic_number);
        assert_eq!(SIMPLE_INDEX_FILE_VERSION, index_metadata.version);
        assert_eq!(0, index_metadata.entry_count());
        assert_eq!(0, index_metadata.cache_size);

        // Without a valid reason the index metadata is not valid.
        assert!(!index_metadata.check_index_metadata());
        index_metadata.reason = IndexWriteToDiskReason::Shutdown as u32;
        assert!(index_metadata.check_index_metadata());
    }

    /// `IndexMetadataTest.Serialize`.
    #[test]
    fn index_metadata_serialize() {
        let index_metadata = IndexMetadata::new(IndexWriteToDiskReason::Shutdown, 123, 456);
        let mut pickle = Pickle::new();
        index_metadata.serialize(&mut pickle);
        let mut new_index_metadata = IndexMetadata::default();
        assert!(new_index_metadata.deserialize(&mut pickle.iter()));
        assert_eq!(index_metadata.magic_number, new_index_metadata.magic_number);
        assert_eq!(index_metadata.version, new_index_metadata.version);
        assert_eq!(index_metadata.reason, new_index_metadata.reason);
        assert_eq!(
            index_metadata.entry_count(),
            new_index_metadata.entry_count()
        );
        assert_eq!(index_metadata.cache_size, new_index_metadata.cache_size);
        assert!(new_index_metadata.check_index_metadata());
    }

    /// The metadata reads a version 8 index: it has no trailer prefetch size.
    #[test]
    fn index_metadata_version_eight_has_no_trailer_prefetch_size() {
        assert!(!v8_metadata(1, 1).app_cache_has_trailer_prefetch_size());
        assert!(IndexMetadata::default().app_cache_has_trailer_prefetch_size());
    }

    /// `SimpleIndexFileTest.Serialize`.
    #[test]
    fn serialize() {
        let mut entries = EntrySet::new();
        let hashes: [u64; 3] = [11, 22, 33];
        let mut metadata_entries = Vec::new();
        let index_metadata = IndexMetadata::new(IndexWriteToDiskReason::Shutdown, 3, 456);
        for (i, hash) in hashes.iter().enumerate() {
            let mut entry = EntryMetadata::with_last_used_time(Time::default(), *hash);
            entry.set_in_memory_data(i as u8);
            insert_in_entry_set(*hash, entry, &mut entries);
            metadata_entries.push(entry);
        }

        let mut pickle =
            SimpleIndexFile::serialize(CacheType::DiskCache, &index_metadata, &entries);
        let when = now();
        SimpleIndexFile::serialize_final_data(when, &mut pickle);
        let bytes = pickle.as_bytes();
        let mut when_index_last_saw_cache = Time::default();
        let mut result = SimpleIndexLoadResult::default();
        SimpleIndexFile::deserialize(
            CacheType::DiskCache,
            &bytes,
            &mut when_index_last_saw_cache,
            &mut result,
        );
        assert!(result.did_load);
        assert_eq!(when, when_index_last_saw_cache);
        assert_eq!(entries.len(), result.entries.len());
        for (i, hash) in hashes.iter().enumerate() {
            let entry = result.entries.get(hash).expect("entry");
            assert!(compare_two_entry_metadata(entry, &metadata_entries[i]));
        }
    }

    /// `SimpleIndexFileTest.SerializeAppCache`.
    #[test]
    fn serialize_app_cache() {
        let mut entries = EntrySet::new();
        let hashes: [u64; 3] = [11, 22, 33];
        // The C++ test has -1 here, which is stored as a uint32_t: u32::MAX.
        let trailer_prefetches: [u32; 3] = [123, u32::MAX, 987];
        let mut metadata_entries = Vec::new();
        let index_metadata = IndexMetadata::new(IndexWriteToDiskReason::Shutdown, 3, 456);
        for i in 0..3 {
            let mut entry =
                EntryMetadata::with_trailer_prefetch_size(trailer_prefetches[i], hashes[i]);
            entry.set_in_memory_data(i as u8);
            insert_in_entry_set(hashes[i], entry, &mut entries);
            metadata_entries.push(entry);
        }

        let mut pickle = SimpleIndexFile::serialize(CacheType::AppCache, &index_metadata, &entries);
        let when = now();
        SimpleIndexFile::serialize_final_data(when, &mut pickle);
        let bytes = pickle.as_bytes();
        let mut when_index_last_saw_cache = Time::default();
        let mut result = SimpleIndexLoadResult::default();
        SimpleIndexFile::deserialize(
            CacheType::AppCache,
            &bytes,
            &mut when_index_last_saw_cache,
            &mut result,
        );
        assert!(result.did_load);
        assert_eq!(when, when_index_last_saw_cache);
        assert_eq!(entries.len(), result.entries.len());
        for i in 0..3 {
            let entry = result.entries.get(&hashes[i]).expect("entry");
            assert!(compare_two_app_cache_entry_metadata(
                entry,
                &metadata_entries[i]
            ));
        }
    }

    /// `SimpleIndexFileTest.ReadV8Format`: the version 8 data is kept when read as a disk cache.
    #[test]
    fn read_v8_format() {
        let hashes: [u64; 3] = [11, 22, 33];
        let mut metadata_entries = Vec::new();
        let v8 = v8_metadata(3, 100 * 1024 * 1024);
        let mut entries = EntrySet::new();
        for (i, hash) in hashes.iter().enumerate() {
            let mut entry = EntryMetadata::with_last_used_time(now(), *hash);
            entry.set_in_memory_data(i as u8);
            insert_in_entry_set(*hash, entry, &mut entries);
            metadata_entries.push(entry);
        }
        let mut pickle = SimpleIndexFile::serialize(CacheType::DiskCache, &v8, &entries);
        let when = now();
        SimpleIndexFile::serialize_final_data(when, &mut pickle);
        let bytes = pickle.as_bytes();

        let mut when_index_last_saw_cache = Time::default();
        let mut result = SimpleIndexLoadResult::default();
        SimpleIndexFile::deserialize(
            CacheType::DiskCache,
            &bytes,
            &mut when_index_last_saw_cache,
            &mut result,
        );
        assert!(result.did_load);
        assert_eq!(when, when_index_last_saw_cache);
        assert_eq!(entries.len(), result.entries.len());
        for (i, hash) in hashes.iter().enumerate() {
            let entry = result.entries.get(hash).expect("entry");
            assert!(compare_two_entry_metadata(entry, &metadata_entries[i]));
        }
    }

    /// `SimpleIndexFileTest.ReadV8FormatAppCache`: the time bits of a version 8
    /// index are not a trailer prefetch size, so they are read as zero.
    #[test]
    fn read_v8_format_app_cache() {
        let hashes: [u64; 3] = [11, 22, 33];
        let mut metadata_entries = Vec::new();
        let v8 = v8_metadata(3, 100 * 1024 * 1024);
        let mut entries = EntrySet::new();
        for (i, hash) in hashes.iter().enumerate() {
            let mut entry = EntryMetadata::with_last_used_time(now(), *hash);
            entry.set_in_memory_data(i as u8);
            insert_in_entry_set(*hash, entry, &mut entries);
            metadata_entries.push(entry);
        }
        let mut pickle = SimpleIndexFile::serialize(CacheType::DiskCache, &v8, &entries);
        SimpleIndexFile::serialize_final_data(now(), &mut pickle);
        let bytes = pickle.as_bytes();

        let mut when_index_last_saw_cache = Time::default();
        let mut result = SimpleIndexLoadResult::default();
        SimpleIndexFile::deserialize(
            CacheType::AppCache,
            &bytes,
            &mut when_index_last_saw_cache,
            &mut result,
        );
        assert!(result.did_load);
        assert_eq!(entries.len(), result.entries.len());
        for (i, hash) in hashes.iter().enumerate() {
            let entry = result.entries.get(hash).expect("entry");
            assert_ne!(
                metadata_entries[i].get_trailer_prefetch_size(),
                entry.get_trailer_prefetch_size()
            );
            assert_eq!(0, entry.get_trailer_prefetch_size());
            assert_eq!(metadata_entries[i].get_entry_size(), entry.get_entry_size());
            assert_eq!(
                metadata_entries[i].get_in_memory_data(),
                entry.get_in_memory_data()
            );
        }
    }

    /// `SimpleIndexFileTest.LegacyIsIndexFileStale`.
    #[test]
    fn legacy_is_index_file_stale() {
        let dir = TempDir::new();
        let cache_path = dir.path().to_path_buf();
        let mut ops = trivial_file_operations();
        let index = index_file_for(&cache_path);
        create_index_file_directory(&index);
        let index_path = index.index_file().to_path_buf();

        let cache_mtime = ops.get_file_info(&cache_path).expect("info").last_modified;
        assert!(SimpleIndexFile::legacy_is_index_file_stale(
            ops.as_mut(),
            cache_mtime,
            &index_path
        ));

        std::fs::write(&index_path, "nothing to be seen here").expect("write");
        let cache_mtime = ops.get_file_info(&cache_path).expect("info").last_modified;
        assert!(!SimpleIndexFile::legacy_is_index_file_stale(
            ops.as_mut(),
            cache_mtime,
            &index_path
        ));

        let past_time = now() - TimeDelta::from_secs(10);
        set_mtime(&index_path, past_time);
        set_mtime(&cache_path, past_time);
        let cache_mtime = ops.get_file_info(&cache_path).expect("info").last_modified;
        assert!(!SimpleIndexFile::legacy_is_index_file_stale(
            ops.as_mut(),
            cache_mtime,
            &index_path
        ));

        let even_older = past_time - TimeDelta::from_secs(10);
        set_mtime(&index_path, even_older);
        assert!(SimpleIndexFile::legacy_is_index_file_stale(
            ops.as_mut(),
            cache_mtime,
            &index_path
        ));
    }

    fn set_mtime(path: &Path, time: Time) {
        // A read-only handle also works on a directory, and `set_modified` does
        // not need write access.
        let file = std::fs::File::open(path).expect("open");
        file.set_modified(time_to_system_time(time))
            .expect("set mtime");
    }

    /// `SimpleIndexFileTest.WriteThenLoadIndex`.
    #[test]
    fn write_then_load_index() {
        let dir = TempDir::new();
        let mut entries = EntrySet::new();
        let hashes: [u64; 3] = [11, 22, 33];
        for hash in hashes {
            insert_in_entry_set(
                hash,
                EntryMetadata::with_last_used_time(Time::default(), hash),
                &mut entries,
            );
        }
        let cache_size = 456;
        let index = index_file_for(dir.path());
        index.write_to_disk(
            CacheType::DiskCache,
            IndexWriteToDiskReason::Shutdown,
            &entries,
            cache_size,
            Some(Box::new(|| {})),
        );
        assert!(index.index_file().exists());
        drop(index);

        let index = index_file_for(dir.path());
        let mut ops = trivial_file_operations();
        let fake_cache_mtime = ops.get_file_info(dir.path()).expect("info").last_modified;
        let load_index_result = Rc::new(RefCell::new(SimpleIndexLoadResult::default()));
        index.load_index_entries(fake_cache_mtime, Box::new(|| {}), load_index_result.clone());

        assert!(index.index_file().exists());
        let result = load_index_result.borrow();
        assert!(result.did_load);
        assert!(!result.flush_required);
        assert_eq!(hashes.len(), result.entries.len());
        for hash in hashes {
            assert!(result.entries.contains_key(&hash));
        }
    }

    /// `SimpleIndexFileTest.LoadCorruptIndex`: the corrupt file is removed, and the index is rebuilt.
    #[test]
    fn load_corrupt_index() {
        let dir = TempDir::new();
        let index = index_file_for(dir.path());
        create_index_file_directory(&index);
        let index_path = index.index_file().to_path_buf();
        std::fs::write(&index_path, "nothing to be seen here").expect("write");
        let mut ops = trivial_file_operations();
        let fake_cache_mtime = ops.get_file_info(&index_path).expect("info").last_modified;
        assert!(!SimpleIndexFile::legacy_is_index_file_stale(
            ops.as_mut(),
            fake_cache_mtime,
            &index_path
        ));

        let load_index_result = Rc::new(RefCell::new(SimpleIndexLoadResult::default()));
        index.load_index_entries(fake_cache_mtime, Box::new(|| {}), load_index_result.clone());

        assert!(!index_path.exists());
        let result = load_index_result.borrow();
        assert!(result.did_load);
        assert!(result.flush_required);
    }

    /// `SimpleIndexFileTest.LoadCorruptIndex2`: the index is a pickle with a wrong header size.
    #[test]
    fn load_corrupt_index2() {
        let dir = TempDir::new();
        let index = index_file_for(dir.path());
        create_index_file_directory(&index);
        let index_path = index.index_file().to_path_buf();
        let mut bad_payload = Pickle::new();
        bad_payload.write_string("nothing to be seen here");
        std::fs::write(&index_path, bad_payload.as_bytes()).expect("write");
        let mut ops = trivial_file_operations();
        let fake_cache_mtime = ops.get_file_info(&index_path).expect("info").last_modified;
        assert!(!SimpleIndexFile::legacy_is_index_file_stale(
            ops.as_mut(),
            fake_cache_mtime,
            &index_path
        ));

        let load_index_result = Rc::new(RefCell::new(SimpleIndexLoadResult::default()));
        index.load_index_entries(fake_cache_mtime, Box::new(|| {}), load_index_result.clone());

        assert!(!index_path.exists());
        let result = load_index_result.borrow();
        assert!(result.did_load);
        assert!(result.flush_required);
    }

    /// `SimpleIndexFileTest.OverwritesStaleTempFile`.
    #[test]
    fn overwrites_stale_temp_file() {
        let dir = TempDir::new();
        let index = index_file_for(dir.path());
        create_index_file_directory(&index);
        let temp_index_path = index.temp_index_file().to_path_buf();
        std::fs::write(&temp_index_path, "nothing to be seen here").expect("write");
        assert!(temp_index_path.exists());

        let mut entries = EntrySet::new();
        insert_in_entry_set(
            11,
            EntryMetadata::with_last_used_time(Time::default(), 11),
            &mut entries,
        );
        index.write_to_disk(
            CacheType::DiskCache,
            IndexWriteToDiskReason::Shutdown,
            &entries,
            120,
            Some(Box::new(|| {})),
        );

        assert!(!temp_index_path.exists());
        assert!(index.index_file().exists());
    }

    /// `SimpleIndexFileTest.WriteReportsUMA`.
    #[test]
    fn write_reports_uma() {
        let dir = TempDir::new();
        let mut entries = EntrySet::new();
        insert_in_entry_set(
            11,
            EntryMetadata::with_last_used_time(Time::default(), 11),
            &mut entries,
        );
        let histograms = Histograms::default();
        let index = SimpleIndexFile::new(
            Rc::new(InlineRunner),
            Rc::new(TrivialFileOperationsFactory::new(Rc::new(OsFileSystem))),
            Rc::new(InlineWorkerPool),
            histograms.clone(),
            CacheType::DiskCache,
            dir.path().to_path_buf(),
        );
        index.write_to_disk(
            CacheType::DiskCache,
            IndexWriteToDiskReason::Shutdown,
            &entries,
            120,
            Some(Box::new(|| {})),
        );

        assert_eq!(1, histograms.total("SimpleCache.Http.IndexWriteResult"));
        assert_eq!(1, histograms.count("SimpleCache.Http.IndexWriteResult", 0));
    }

    /// The entry files are restored from their names and sizes. Other files are
    /// ignored, and a file named `todelete_*` is deleted.
    #[test]
    fn restore_from_disk_reads_entry_files_and_deletes_todelete() {
        let dir = TempDir::new();
        let mut ops = trivial_file_operations();
        std::fs::write(dir.path().join("0000000000000011_0"), vec![0u8; 300]).expect("write");
        std::fs::write(dir.path().join("short"), b"x").expect("write");
        std::fs::write(dir.path().join("zzzzzzzzzzzzzzzz_0"), b"x").expect("write");
        std::fs::write(dir.path().join("todelete_0000000000000012_0"), b"x").expect("write");
        let index_path = dir.path().join(INDEX_DIRECTORY).join(INDEX_FILE_NAME);
        std::fs::create_dir_all(index_path.parent().expect("parent")).expect("create");

        let mut result = SimpleIndexLoadResult::default();
        SimpleIndexFile::sync_restore_from_disk(
            ops.as_mut(),
            CacheType::DiskCache,
            dir.path(),
            &index_path,
            &mut result,
        );

        assert!(result.did_load);
        assert!(result.flush_required);
        assert_eq!(1, result.entries.len());
        let entry = result.entries.get(&0x11).expect("entry 0x11");
        // 300 bytes rounded up to 256-byte blocks.
        assert_eq!(512, entry.get_entry_size());
        assert!(!entry.get_last_used_time().is_null());
        assert!(!dir.path().join("todelete_0000000000000012_0").exists());
        assert!(dir.path().join("short").exists());
    }

    /// A file whose size does not fit in 32 bits gets the placeholder size.
    #[test]
    fn restore_from_disk_uses_placeholder_for_invalid_size() {
        let mut entries = EntrySet::new();
        let mut ops = trivial_file_operations();
        let dir = TempDir::new();
        let path = dir.path().join("0000000000000021_0");
        std::fs::write(&path, b"x").expect("write");
        process_entry_file(
            ops.as_mut(),
            CacheType::DiskCache,
            &mut entries,
            &path,
            Time::default(),
            now(),
            -1,
        );
        // The placeholder is 32768 bytes, which is 128 blocks of 256 bytes.
        assert_eq!(entries.get(&0x21).map(|e| e.get_entry_size()), Some(32768));
    }

    /// A file of a second stream adds its size to the entry that is already there.
    #[test]
    fn restore_from_disk_adds_sizes_of_streams() {
        let mut entries = EntrySet::new();
        let mut ops = trivial_file_operations();
        let dir = TempDir::new();
        let first = dir.path().join("0000000000000031_0");
        let second = dir.path().join("0000000000000031_1");
        std::fs::write(&first, b"x").expect("write");
        std::fs::write(&second, b"x").expect("write");
        process_entry_file(
            ops.as_mut(),
            CacheType::DiskCache,
            &mut entries,
            &first,
            now(),
            now(),
            256,
        );
        process_entry_file(
            ops.as_mut(),
            CacheType::DiskCache,
            &mut entries,
            &second,
            now(),
            now(),
            512,
        );
        assert_eq!(768, entries.get(&0x31).expect("entry").get_entry_size());
    }

    /// Damaged index data does not load: a cut file, a changed byte, and a
    /// count of entries that the data does not hold.
    #[test]
    fn deserialize_rejects_damaged_data() {
        let mut entries = EntrySet::new();
        insert_in_entry_set(
            11,
            EntryMetadata::with_last_used_time(now(), 300),
            &mut entries,
        );
        insert_in_entry_set(
            22,
            EntryMetadata::with_last_used_time(now(), 300),
            &mut entries,
        );
        let metadata = IndexMetadata::new(IndexWriteToDiskReason::Idle, 2, 600);
        let mut pickle = SimpleIndexFile::serialize(CacheType::DiskCache, &metadata, &entries);
        SimpleIndexFile::serialize_final_data(now(), &mut pickle);
        let good = pickle.as_bytes();

        let mut when = Time::default();
        let mut result = SimpleIndexLoadResult::default();
        SimpleIndexFile::deserialize(CacheType::DiskCache, &good, &mut when, &mut result);
        assert!(result.did_load);

        // Cut at every length: none of them loads.
        for len in 0..good.len() {
            let mut result = SimpleIndexLoadResult::default();
            let mut when = Time::default();
            SimpleIndexFile::deserialize(
                CacheType::DiskCache,
                &good[..len],
                &mut when,
                &mut result,
            );
            assert!(!result.did_load, "cut at {len}");
            assert!(result.entries.is_empty(), "cut at {len}");
        }

        // A changed payload byte fails the CRC.
        let mut changed = good.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        let mut result = SimpleIndexLoadResult::default();
        SimpleIndexFile::deserialize(CacheType::DiskCache, &changed, &mut when, &mut result);
        assert!(!result.did_load);

        // A count of entries that the data does not hold, with a valid CRC.
        let big = IndexMetadata::new(IndexWriteToDiskReason::Idle, 999_999, 0);
        let mut pickle = SimpleIndexFile::serialize(CacheType::DiskCache, &big, &EntrySet::new());
        SimpleIndexFile::serialize_final_data(now(), &mut pickle);
        let mut result = SimpleIndexLoadResult::default();
        SimpleIndexFile::deserialize(
            CacheType::DiskCache,
            &pickle.as_bytes(),
            &mut when,
            &mut result,
        );
        assert!(!result.did_load);
        assert!(result.entries.is_empty());
    }

    /// A count over the limit of the index is rejected.
    #[test]
    fn check_index_metadata_rejects_too_many_entries() {
        let metadata =
            IndexMetadata::new(IndexWriteToDiskReason::Idle, MAX_ENTRIES_IN_INDEX + 1, 0);
        assert!(!metadata.check_index_metadata());
    }
}
