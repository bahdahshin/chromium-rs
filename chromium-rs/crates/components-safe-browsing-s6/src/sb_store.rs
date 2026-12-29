// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The base of the Safe Browsing V4 and V5 stores.
//!
//! Port of `components/safe_browsing/core/browser/db/sb_store.{h,cc}`.
//!
//! Differences from the C++:
//! - Protobuf streams are replaced by a read of the whole file, then a decode
//!   of the bytes. The results are the same.
//! - The file streams read in blocks of 8192 bytes, and `Skip` uses a seek when
//!   the file supports it and reads otherwise.
//! - The checksum uses the [`Primitives`] that the caller passes, since the
//!   crate does not implement cryptography itself.
//! - `HashPrefixList` is not ported by any crate. The write loop is generic
//!   over [`HashPrefixContainer`], so it needs no `HashPrefixList`.
//! - The two `crx_file::id_util` functions that the store calls are copied into
//!   `crx_id_util`, since no crate ports that header.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::strings::match_pattern;
use chromium_base::time::Time;
use chromium_proto::components::safe_browsing::core::browser::db::v4_store::V4StoreFileFormat;
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::HashList;
use chromium_proto::components::safe_browsing::core::common::proto::v5_store::V5StoreFileFormat;
use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_DatabaseInfo_StoreInfo as StoreInfo;
use chromium_proto::wire::Message;
use components_safe_browsing_s1::sb_store_file_format::SbStoreFileFormat;
use components_safe_browsing_s4::sb_protocol_manager_util::{
    get_uma_suffix_for_store, HashPrefixStr, ListIdentifier, ListInfo, ListUpdateResponse,
    PrefixSize,
};
use crypto_s1::hash::{HashKind, Hasher, SHA256_SIZE};
use crypto_s1::primitives::Primitives;

use crate::crx_id_util::{generate_id_from_hash, id_is_valid};
use crate::file_error::{os_error_to_file_error, FileError};
use crate::hash_prefix_container::{HashPrefixContainer, WriteSession};
use crate::histograms::histograms;
use crate::task_runner::SequencedTaskRunner;

/// `SBStore::kFileMagic`.
pub const FILE_MAGIC: u32 = 0x600D_71FE;
/// `SBStore::kV4FileVersion`.
pub const V4_FILE_VERSION: u32 = 9;
/// `SBStore::kV5FileVersion`.
pub const V5_FILE_VERSION: u32 = 10;

const URL_SOCENG_V5_UMA_SUFFIX: &str = ".UrlSoceng_v5";
const CHROME_EXT_MALWARE_V5_UMA_SUFFIX: &str = ".ChromeExtMalware_v5";
const URL_MAL_BIN_V5_UMA_SUFFIX: &str = ".UrlMalBin_v5";
const URL_SOCENG_V4_UMA_SUFFIX: &str = ".UrlSoceng";
const CHROME_EXT_MALWARE_V4_UMA_SUFFIX: &str = ".ChromeExtMalware";
const URL_MAL_BIN_V4_UMA_SUFFIX: &str = ".UrlMalBin";

/// The block size of the file streams.
const BLOCK_SIZE: usize = 8192;

/// `SBStoreUpdateResult`: the events of applying an update, for logging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SbStoreUpdateResult {
    /// No errors.
    Success = 0,
    /// The update contains a prefix that is already in the store.
    AdditionsHasExistingPrefixFailure = 1,
    /// One or more removal indices are greater than the number of prefixes.
    RemovalsIndexTooLargeFailure = 2,
    /// The state of the store does not match the checksum from the server.
    ChecksumMismatchFailure = 3,
}

/// `SBStoreWriteResult`: the failures of writing the file to disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SbStoreWriteResult {
    /// An unexpected error occurred while writing the file.
    UnexpectedWriteFailure = 0,
    /// The number of bytes written differs from the size of the proto.
    UnexpectedBytesWrittenFailure = 1,
    /// Renaming the temporary file to the store file failed.
    UnableToRenameFailure = 2,
}

/// `SafeBrowsingUpdateCategory`: the kinds of update responses. The values are
/// persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafeBrowsingUpdateCategory {
    /// The first update after an attempted disk migration, with a partial update.
    PostMigrationPartialUpdate = 0,
    /// The first update after an attempted disk migration, with a full update.
    PostMigrationFullUpdate = 1,
    /// A new database with a partial update. This is never expected to be logged.
    NewDatabasePartialUpdate = 2,
    /// A new database with a full update.
    NewDatabaseFullUpdate = 3,
    /// A steady-state database with a partial update.
    RegularPartialUpdate = 4,
    /// A steady-state database with a full update.
    RegularFullUpdate = 5,
}

/// `SafeBrowsingUpdateCategory::kMaxValue`.
pub const SAFE_BROWSING_UPDATE_CATEGORY_MAX_VALUE: SafeBrowsingUpdateCategory =
    SafeBrowsingUpdateCategory::RegularFullUpdate;

/// `StoreReadResult`: the failures of reading a V4 store file. The values are
/// not persisted in order, but the numbers are kept for the histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreReadResult {
    /// No errors.
    ReadSuccess = 0,
    /// Reserved for errors in parsing this enum.
    UnexpectedReadFailure = 1,
    /// The contents of the file could not be read.
    FileUnreadableFailure = 2,
    /// The file was found to be empty.
    FileEmptyFailure = 3,
    /// The contents could not be parsed as a V4StoreFileFormat.
    ProtoParsingFailure = 4,
    /// The magic number did not match.
    UnexpectedMagicNumberFailure = 5,
    /// The version of the file is not one that this code can read.
    FileVersionIncompatibleFailure = 6,
    /// The rest of the file could not be parsed as a ListUpdateResponse.
    HashPrefixInfoMissingFailure = 7,
    /// The hash prefix map could not be generated from the updates on disk.
    HashPrefixMapGenerationFailure = 8,
    /// A failure while migrating between in-memory and mmap file formats.
    MigrationFailure = 9,
    /// The file is in a pre-mmap migration format, which is no longer supported.
    PreMmapMigrationFileFormatFailure = 10,
    /// Failed to migrate from V5 to V4.
    V5ToV4MigrationFailure = 11,
    /// V5 to V4 migration was ineligible, and wiping V5 succeeded.
    V5ToV4MigrationWipedSuccessfully = 12,
}

/// `StoreReadResult::STORE_READ_RESULT_MAX`.
pub const STORE_READ_RESULT_MAX: i32 = 13;

/// `V5StoreReadResult`: the failures of reading a V5 store file. The values are
/// persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum V5StoreReadResult {
    /// No errors.
    ReadSuccess = 0,
    /// Reserved for errors in parsing this enum.
    UnexpectedReadFailure = 1,
    /// The store file could not be opened, for example because it is missing.
    FileOpenFailure = 2,
    /// The file was found to be empty.
    FileEmptyFailure = 3,
    /// The contents could not be parsed as a V5StoreFileFormat.
    ProtoParsingFailure = 4,
    /// The magic number did not match.
    UnexpectedMagicNumberFailure = 5,
    /// The version of the file is not one that this code can read.
    FileVersionIncompatibleFailure = 6,
    /// The rest of the file could not be parsed.
    HashPrefixInfoMissingFailure = 7,
    /// The hash prefix list could not be generated from the updates on disk.
    HashPrefixListGenerationFailure = 8,
    /// A read error occurred while parsing the file.
    FileReadFailure = 9,
    /// Failed to migrate from V4 to V5.
    V4ToV5MigrationFailure = 10,
    /// Migration was needed but the store was ineligible, and wiping V4 succeeded.
    V4ToV5MigrationWipedSuccessfully = 11,
}

/// `BaseFileOutputStream::CopyingBaseFileOutputStream`: writes to a file that
/// is created, and overwritten if it exists.
#[derive(Debug)]
pub struct CopyingBaseFileOutputStream {
    file: Option<File>,
    error: FileError,
}

impl CopyingBaseFileOutputStream {
    /// Creates and opens `output_file`, overwriting any previous contents.
    pub fn new(output_file: &Path) -> Self {
        match OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(output_file)
        {
            Ok(file) => Self {
                file: Some(file),
                error: FileError::Ok,
            },
            Err(error) => Self {
                file: None,
                error: os_error_to_file_error(&error),
            },
        }
    }

    /// The error that closed the file, or `Ok` while the file is open.
    pub fn get_error(&self) -> FileError {
        self.error
    }

    /// Writes all of `buffer`. Returns false, and closes the file, on error.
    pub fn write(&mut self, buffer: &[u8]) -> bool {
        let Some(file) = self.file.as_mut() else {
            return false;
        };
        match file.write_all(buffer) {
            Ok(()) => true,
            Err(error) => {
                self.error = os_error_to_file_error(&error);
                self.file = None;
                false
            }
        }
    }
}

/// `BaseFileOutputStream`: a serialized message written to a file.
#[derive(Debug)]
pub struct BaseFileOutputStream {
    stream: CopyingBaseFileOutputStream,
    byte_count: i64,
}

impl BaseFileOutputStream {
    /// Creates and opens `output_file`, overwriting any previous contents.
    pub fn new(output_file: &Path) -> Self {
        Self {
            stream: CopyingBaseFileOutputStream::new(output_file),
            byte_count: 0,
        }
    }

    /// The error that closed the file, or `Ok` while the file is open.
    pub fn get_error(&self) -> FileError {
        self.stream.get_error()
    }

    /// Writes `data`, and counts the bytes that were written.
    pub fn write_bytes(&mut self, data: &[u8]) -> bool {
        if self.stream.write(data) {
            self.byte_count += data.len() as i64;
            true
        } else {
            false
        }
    }

    /// Reports whether the stream is still open, which is the error state of
    /// the C++ `CopyingOutputStreamAdaptor::Flush`.
    pub fn flush(&mut self) -> bool {
        self.stream.file.is_some()
    }

    /// The number of bytes written.
    pub fn byte_count(&self) -> i64 {
        self.byte_count
    }
}

/// `BaseFileInputStream::CopyingBaseFileInputStream`: reads from a file that is
/// opened for reading.
#[derive(Debug)]
pub struct CopyingBaseFileInputStream {
    file: Option<File>,
    error: FileError,
}

impl CopyingBaseFileInputStream {
    /// Opens `input_file`.
    pub fn new(input_file: &Path) -> Self {
        match File::open(input_file) {
            Ok(file) => Self {
                file: Some(file),
                error: FileError::Ok,
            },
            Err(error) => Self {
                file: None,
                error: os_error_to_file_error(&error),
            },
        }
    }

    /// The error that closed the file, or `Ok` while the file is open.
    pub fn get_error(&self) -> FileError {
        self.error
    }

    /// Reads up to `buffer.len()` bytes. Returns the number of bytes, 0 at the
    /// end of the file, or -1 on error, which also closes the file.
    pub fn read(&mut self, buffer: &mut [u8]) -> i32 {
        let Some(file) = self.file.as_mut() else {
            return -1;
        };
        match file.read(buffer) {
            Ok(count) => i32::try_from(count).unwrap_or(i32::MAX),
            Err(error) => {
                self.error = os_error_to_file_error(&error);
                self.file = None;
                -1
            }
        }
    }

    /// Skips `count` bytes. A seek is used when it works. Otherwise the bytes
    /// are read and discarded. Returns 0 when all of them were skipped, and -1
    /// otherwise.
    pub fn skip(&mut self, count: i32) -> i32 {
        if let Some(file) = self.file.as_mut() {
            if file.seek(SeekFrom::Current(i64::from(count))).is_ok() {
                return count;
            }
        }
        let mut scratch = [0u8; 4096];
        let mut remaining = count;
        while remaining > 0 {
            let wanted = usize::try_from(remaining)
                .unwrap_or(usize::MAX)
                .min(scratch.len());
            let Some(chunk) = scratch.get_mut(..wanted) else {
                return -1;
            };
            let bytes = self.read(chunk);
            if bytes <= 0 {
                return -1;
            }
            remaining -= bytes;
        }
        0
    }
}

/// `BaseFileInputStream`: a file read in blocks, which can be backed up.
#[derive(Debug)]
pub struct BaseFileInputStream {
    stream: CopyingBaseFileInputStream,
    /// The block that was read last.
    buffer: Vec<u8>,
    /// The index in `buffer` of the next byte to return.
    position: usize,
    /// The stream offset of `buffer[0]`.
    chunk_start: i64,
}

impl BaseFileInputStream {
    /// Opens `input_file`.
    pub fn new(input_file: &Path) -> Self {
        Self {
            stream: CopyingBaseFileInputStream::new(input_file),
            buffer: Vec::new(),
            position: 0,
            chunk_start: 0,
        }
    }

    /// The error that closed the file, or `Ok` while the file is open.
    pub fn get_error(&self) -> FileError {
        self.stream.get_error()
    }

    /// `Next()`: the rest of the current block, or the next block. Returns
    /// `None` at the end of the file and on error.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&[u8]> {
        if self.position >= self.buffer.len() {
            let mut block = vec![0u8; BLOCK_SIZE];
            let count = self.stream.read(&mut block);
            let count = usize::try_from(count).ok().filter(|count| *count > 0)?;
            block.truncate(count);
            self.chunk_start += self.buffer.len() as i64;
            self.buffer = block;
            self.position = 0;
        }
        let start = self.position;
        self.position = self.buffer.len();
        self.buffer.get(start..)
    }

    /// `BackUp(count)`: returns the last `count` bytes that `next` gave out.
    pub fn back_up(&mut self, count: i32) {
        let count = usize::try_from(count).unwrap_or(0);
        debug_assert!(count <= self.position);
        self.position = self.position.saturating_sub(count);
    }

    /// `Skip(count)`: skips `count` bytes. Returns false if the file ends or
    /// fails first.
    pub fn skip(&mut self, count: i32) -> bool {
        let available = self.buffer.len() - self.position;
        let Ok(available_i32) = i32::try_from(available) else {
            return false;
        };
        if count <= available_i32 {
            self.position += usize::try_from(count).unwrap_or(0);
            return true;
        }
        let rest = count - available_i32;
        if self.stream.skip(rest) < 0 {
            return false;
        }
        self.chunk_start += self.buffer.len() as i64 + i64::from(rest);
        self.buffer.clear();
        self.position = 0;
        true
    }

    /// `ByteCount()`: the number of bytes that were given out.
    pub fn byte_count(&self) -> i64 {
        self.chunk_start + self.position as i64
    }

    /// Reads the rest of the file. Used by the parsers, which decode the bytes.
    fn read_to_end(&mut self) -> Vec<u8> {
        let mut data = Vec::new();
        while let Some(chunk) = self.next() {
            data.extend_from_slice(chunk);
        }
        data
    }
}

/// `SBStoreFactory`: creates the stores for the lists.
pub trait SbStoreFactory {
    /// `CreateStore`.
    fn create_store(
        &self,
        db_task_runner: Rc<dyn SequencedTaskRunner>,
        base_path: &Path,
        list_info: &ListInfo,
    ) -> SbStorePtr;
}

/// `SBUpdateResponse`: holds a V4 or a V5 response. A shared wrapper makes the
/// transition from V4 to V5 easier.
#[derive(Default)]
pub struct SbUpdateResponse {
    pub v4_response: Option<Box<ListUpdateResponse>>,
    pub v5_response: Option<Box<HashList>>,
}

/// `SBUpdateResponseMap`: the responses by list.
pub type SbUpdateResponseMap = std::collections::HashMap<ListIdentifier, Box<SbUpdateResponse>>;

/// `UpdatedStoreReadyCallback`: receives the updated store, or `None` if the
/// update failed.
pub type UpdatedStoreReadyCallback = Box<dyn FnOnce(Option<SbStorePtr>)>;

/// `SBStoreDeleter`: deletes a store on its task runner.
pub struct SbStoreDeleter {
    task_runner: Rc<dyn SequencedTaskRunner>,
}

impl SbStoreDeleter {
    /// `SBStoreDeleter(task_runner)`.
    pub fn new(task_runner: Rc<dyn SequencedTaskRunner>) -> Self {
        Self { task_runner }
    }

    /// `operator()`: deletes `store` now on its own task runner, and otherwise
    /// deletes it soon on that runner.
    pub fn delete(&self, store: Box<dyn SbStore>) {
        if self.task_runner.runs_tasks_in_current_sequence() {
            drop(store);
        } else {
            self.task_runner.post_task(Box::new(move || drop(store)));
        }
    }
}

/// `SBStorePtr`: a store that is deleted by its [`SbStoreDeleter`].
pub struct SbStorePtr {
    store: Option<Box<dyn SbStore>>,
    deleter: SbStoreDeleter,
}

impl SbStorePtr {
    /// Holds `store`, which the deleter deletes.
    pub fn new(store: Box<dyn SbStore>, deleter: SbStoreDeleter) -> Self {
        Self {
            store: Some(store),
            deleter,
        }
    }
}

impl Deref for SbStorePtr {
    type Target = dyn SbStore;

    fn deref(&self) -> &Self::Target {
        let Some(store) = self.store.as_deref() else {
            unreachable!("an SBStorePtr is used only until it is dropped");
        };
        store
    }
}

impl DerefMut for SbStorePtr {
    fn deref_mut(&mut self) -> &mut Self::Target {
        let Some(store) = self.store.as_deref_mut() else {
            unreachable!("an SBStorePtr is used only until it is dropped");
        };
        store
    }
}

impl Drop for SbStorePtr {
    fn drop(&mut self) {
        if let Some(store) = self.store.take() {
            self.deleter.delete(store);
        }
    }
}

/// The fields of `SBStore`, which every store holds.
pub struct SbStoreBase {
    /// The size of the file on disk for this store.
    pub file_size: i64,
    /// True if the file was read and parsed, or populated from a full update.
    pub has_valid_data: bool,
    /// When the store was last updated.
    pub last_apply_update_time_millis: Time,
    /// The path of the store file.
    pub store_path: PathBuf,
    /// The runner on which the store is used.
    pub task_runner: Rc<dyn SequencedTaskRunner>,
    /// Counts the calls of `has_valid_data`, which records every 256th call.
    pub record_has_valid_data_counter: u8,
}

impl SbStoreBase {
    /// `SBStore(task_runner, store_path, old_file_size)`. The constructor does
    /// not read the file. `old_file_size` is the size of the existing file, so
    /// that the size can be reported even if writing the new file fails.
    pub fn new(
        task_runner: Rc<dyn SequencedTaskRunner>,
        store_path: &Path,
        old_file_size: i64,
    ) -> Self {
        Self {
            file_size: old_file_size,
            has_valid_data: false,
            last_apply_update_time_millis: Time::default(),
            store_path: store_path.to_path_buf(),
            task_runner,
            record_has_valid_data_counter: 0,
        }
    }
}

/// `SBStore`: the base of the V4 and V5 stores.
pub trait SbStore {
    /// The fields that every store holds.
    fn base(&self) -> &SbStoreBase;

    /// The fields that every store holds, for writing.
    fn base_mut(&mut self) -> &mut SbStoreBase;

    /// `HasValidData()`: whether the store has valid contents. Every 256th call
    /// records the state in the histograms.
    fn has_valid_data(&mut self) -> bool {
        let counter = self.base().record_has_valid_data_counter.wrapping_add(1);
        self.base_mut().record_has_valid_data_counter = counter;
        if counter == 1 {
            let metric_prefix = self.get_metric_prefix();
            log_has_valid_data_histograms(self.base(), &metric_prefix);
        }
        self.base().has_valid_data
    }

    /// `store_path()`.
    fn store_path(&self) -> &Path {
        &self.base().store_path
    }

    /// `file_size()`.
    fn file_size(&self) -> i64 {
        self.base().file_size
    }

    /// The paths of the main store file and of the active hash prefix files.
    fn get_paths_in_use(&self) -> Vec<PathBuf>;

    /// Records, in kilobytes, the size of the store file, with `base_metric`
    /// as the prefix and the file name as the suffix. Returns the size in bytes.
    fn record_and_return_file_size(&self, base_metric: &str) -> i64 {
        let suffix = get_uma_suffix_for_store(&self.base().store_path);
        let file_size = self.base().file_size;
        let file_size_kilobytes = file_size / 1024;
        histograms().record(&format!("{base_metric}{suffix}"), file_size_kilobytes);

        // A linear histogram for UrlSoceng, whose size is too large for the
        // histogram above, in megabytes.
        if suffix == URL_SOCENG_V4_UMA_SUFFIX || suffix == URL_SOCENG_V5_UMA_SUFFIX {
            let file_size_megabytes = file_size_kilobytes / 1024;
            histograms().record(&format!("{base_metric}Linear{suffix}"), file_size_megabytes);
        }

        // A linear histogram for ChromeExtMalware and UrlMalBin, in 100 kB.
        if suffix == CHROME_EXT_MALWARE_V4_UMA_SUFFIX
            || suffix == CHROME_EXT_MALWARE_V5_UMA_SUFFIX
            || suffix == URL_MAL_BIN_V4_UMA_SUFFIX
            || suffix == URL_MAL_BIN_V5_UMA_SUFFIX
        {
            let file_size_100_kb = file_size_kilobytes / 100;
            histograms().record(&format!("{base_metric}Linear{suffix}"), file_size_100_kb);
        }
        file_size
    }

    /// Resets the internal state.
    fn reset(&mut self);

    /// Checks that the checksum of the prefixes, in sorted order, matches the
    /// expected value. It can take a long time, so it runs after the store is
    /// loaded. Returns true if it matches.
    fn verify_checksum(&mut self) -> bool;

    /// `CollectStoreInfo`: fills in the store information of the DatabaseInfo.
    fn collect_store_info(&self, store_info: &mut StoreInfo) {
        let base = self.base();
        let suffix = get_uma_suffix_for_store(&base.store_path);
        // Strip the '.' at the front.
        store_info.file_name = Some(suffix.get(1..).unwrap_or_default().to_owned());
        store_info.file_size_bytes = Some(base.file_size);
        store_info.state = Some(String::from_utf8_lossy(self.get_store_state()).into_owned());
        // `InMillisecondsSinceUnixEpoch()` gives 0 for the null time.
        let millis = if base.last_apply_update_time_millis.is_null() {
            0
        } else {
            (base.last_apply_update_time_millis - Time::UNIX_EPOCH).in_millis()
        };
        if millis != 0 {
            store_info.last_apply_update_time_millis = Some(millis as u64);
        }
    }

    /// Updates the store with the response from the Safe Browsing service.
    /// `callback` runs on `runner` once the update has been processed.
    fn apply_update(
        &mut self,
        response: Box<SbUpdateResponse>,
        runner: Rc<dyn SequencedTaskRunner>,
        callback: UpdatedStoreReadyCallback,
    );

    /// A hash prefix of this store that matches `full_hash`, or an empty one.
    fn get_matching_hash_prefix(&mut self, full_hash: &[u8]) -> HashPrefixStr;

    /// The state of the store: the state for V4, the version for V5. These are
    /// the exact bytes of the server, which are sent back to it.
    fn get_store_state(&self) -> &[u8];

    /// The prefix of the histogram names of this store.
    fn get_metric_prefix(&self) -> String;
}

/// `SBStore::LogHasValidDataHistograms`.
fn log_has_valid_data_histograms(base: &SbStoreBase, metric_prefix: &str) {
    let suffix = get_uma_suffix_for_store(&base.store_path);
    // The SBStore suffix has no "_v5", so that SBStore logs compare directly
    // between V4 and V5.
    let mut sb_store_suffix = suffix.clone();
    if sb_store_suffix.ends_with("_v5") {
        let length = sb_store_suffix.len() - 3;
        sb_store_suffix.truncate(length);
    }
    record_boolean_with_and_without_suffix(
        "SafeBrowsing.SBStore.IsStoreValid",
        base.has_valid_data,
        &sb_store_suffix,
    );
    record_boolean_with_and_without_suffix(
        &format!("{metric_prefix}.IsStoreValid"),
        base.has_valid_data,
        &suffix,
    );
}

/// `SBStore::RecordBooleanWithAndWithoutSuffix`.
fn record_boolean_with_and_without_suffix(metric: &str, value: bool, suffix: &str) {
    histograms().record(metric, i64::from(value));
    histograms().record(&format!("{metric}{suffix}"), i64::from(value));
}

/// `SBStore::ParseAndValidateV4StoreFileFormat`: reads and checks the V4 file.
/// `file_size`, if given, receives the number of bytes read.
pub fn parse_and_validate_v4_store_file_format(
    store_path: &Path,
    file_format: &mut V4StoreFileFormat,
    file_size: Option<&mut i64>,
) -> StoreReadResult {
    let mut input_stream = BaseFileInputStream::new(store_path);
    let data = input_stream.read_to_end();
    let parsed = match V4StoreFileFormat::decode(&data) {
        Ok(parsed) => parsed,
        Err(_) => {
            return if input_stream.get_error() != FileError::Ok {
                StoreReadResult::FileUnreadableFailure
            } else {
                StoreReadResult::ProtoParsingFailure
            };
        }
    };
    *file_format = parsed;

    // Parsing succeeds for a missing file, so the error must be checked too.
    if input_stream.get_error() != FileError::Ok {
        return StoreReadResult::FileUnreadableFailure;
    }
    let bytes_read = input_stream.byte_count();
    if bytes_read == 0 {
        return StoreReadResult::FileEmptyFailure;
    }
    if let Some(file_size) = file_size {
        *file_size = bytes_read;
    }

    if file_format.magic_number() != FILE_MAGIC {
        return StoreReadResult::UnexpectedMagicNumberFailure;
    }
    if file_format.version_number() != V4_FILE_VERSION {
        return StoreReadResult::FileVersionIncompatibleFailure;
    }
    if !file_format.has_list_update_response() {
        return StoreReadResult::HashPrefixInfoMissingFailure;
    }
    if !file_format.list_update_response().additions.is_empty() {
        return StoreReadResult::PreMmapMigrationFileFormatFailure;
    }
    StoreReadResult::ReadSuccess
}

/// `SBStore::ParseAndValidateV5StoreFileFormat`: reads and checks the V5 file.
/// `file_size`, if given, receives the number of bytes read.
pub fn parse_and_validate_v5_store_file_format(
    store_path: &Path,
    file_format: &mut V5StoreFileFormat,
    file_size: Option<&mut i64>,
) -> V5StoreReadResult {
    let mut input_stream = BaseFileInputStream::new(store_path);
    let data = input_stream.read_to_end();
    let parsed = match V5StoreFileFormat::decode(&data) {
        Ok(parsed) => parsed,
        Err(_) => {
            return if input_stream.get_error() != FileError::Ok {
                V5StoreReadResult::FileReadFailure
            } else {
                V5StoreReadResult::ProtoParsingFailure
            };
        }
    };
    *file_format = parsed;

    // Parsing succeeds for a missing file, so the error must be checked too.
    if input_stream.get_error() != FileError::Ok {
        return V5StoreReadResult::FileOpenFailure;
    }
    let bytes_read = input_stream.byte_count();
    if bytes_read == 0 {
        return V5StoreReadResult::FileEmptyFailure;
    }
    if let Some(file_size) = file_size {
        *file_size = bytes_read;
    }

    if file_format.magic_number() != FILE_MAGIC {
        return V5StoreReadResult::UnexpectedMagicNumberFailure;
    }
    if file_format.file_version() != V5_FILE_VERSION {
        return V5StoreReadResult::FileVersionIncompatibleFailure;
    }
    if !file_format.has_list_details() {
        return V5StoreReadResult::HashPrefixInfoMissingFailure;
    }
    V5StoreReadResult::ReadSuccess
}

/// `SBStore::ExtensionIdToHash`: converts a 32-character extension ID into its
/// 16 raw bytes.
///
/// # Panics
///
/// Panics if `extension_id` is not a valid ID, as the C++ `CHECK`s do.
pub fn extension_id_to_hash(extension_id: &[u8]) -> Vec<u8> {
    assert_eq!(extension_id.len(), 32);
    assert!(id_is_valid(extension_id));
    extension_id
        .chunks_exact(2)
        .map(|pair| match pair {
            [high, low] => {
                let val1 = high.to_ascii_lowercase().wrapping_sub(b'a');
                let val2 = low.to_ascii_lowercase().wrapping_sub(b'a');
                (val1 << 4) | val2
            }
            _ => 0,
        })
        .collect()
}

/// `SBStore::ExtensionHashToId`: converts the 16 raw bytes of an extension ID
/// into its 32-character ID.
///
/// # Panics
///
/// Panics if `extension_hash` is not 16 bytes, as the C++ `CHECK` does.
pub fn extension_hash_to_id(extension_hash: &[u8]) -> String {
    assert_eq!(extension_hash.len(), 16);
    generate_id_from_hash(extension_hash)
}

/// The first `size` bytes of `prefixes`, which must hold them.
fn first_prefix(prefixes: &[u8], size: usize) -> &[u8] {
    assert!(prefixes.len() >= size, "fewer bytes than a prefix");
    prefixes.split_at(size).0
}

/// `get_skip_count` of `SBStore::MergeUpdateLoop`: how many prefixes of
/// `prefixes` are lower than `limit_prefix`, which is found with a binary
/// search over the sorted prefixes.
fn get_skip_count(prefix_size: usize, prefixes: &[u8], limit_prefix: &[u8]) -> usize {
    let element = |index: usize| -> &[u8] {
        index
            .checked_mul(prefix_size)
            .and_then(|from| prefixes.get(from..from.checked_add(prefix_size)?))
            .unwrap_or(&[])
    };
    let num_prefixes = prefixes.len() / prefix_size;
    if num_prefixes < 2 || element(1) >= limit_prefix {
        return 1;
    }
    let mut left = 2;
    let mut right = num_prefixes;
    let mut run_length = 1;
    while left <= right {
        let mid = left + (right - left) / 2;
        if element(mid - 1) < limit_prefix {
            run_length = mid;
            left = mid + 1;
        } else {
            right = mid - 1;
        }
    }
    run_length
}

/// A removal index of a store update: a 32-bit unsigned number, or a signed
/// one that must not be negative.
pub trait RemovalIndex: Copy {
    /// The index as an unsigned number.
    ///
    /// # Panics
    ///
    /// Panics if the index is negative, as the C++ `checked_cast` CHECK does.
    fn as_index(self) -> u32;
}

impl RemovalIndex for i32 {
    fn as_index(self) -> u32 {
        assert!(self >= 0, "a removal index is negative");
        self as u32
    }
}

impl RemovalIndex for u32 {
    fn as_index(self) -> u32 {
        self
    }
}

/// `SBStore::MergeUpdateLoop`: merges the sorted `old_prefixes` and
/// `new_prefixes`, skipping the old prefixes at the indices of `raw_removals`,
/// and appends the result to `out_container`. If `expected_checksum` is not
/// empty, the SHA-256 of the merged prefixes must match it.
///
/// # Panics
///
/// Panics if `prefix_size` is zero, or if a prefix is shorter than
/// `prefix_size`, as the C++ `CHECK`s do.
pub fn merge_update_loop<R: RemovalIndex>(
    primitives: &dyn Primitives,
    prefix_size: PrefixSize,
    old_prefixes: &[u8],
    new_prefixes: &[u8],
    raw_removals: Option<&[R]>,
    expected_checksum: &[u8],
    out_container: &mut dyn HashPrefixContainer,
) -> SbStoreUpdateResult {
    assert!(prefix_size > 0, "the prefix size is zero");
    let mut old = old_prefixes;
    let mut new = new_prefixes;
    // The position in `raw_removals`, which is C++ `removals_iter`.
    let mut removals_pos: usize = 0;
    // The number of prefixes taken from the old list, so far.
    let mut total_picked_from_old: u32 = 0;
    let calculate_checksum = !expected_checksum.is_empty();
    let mut checksum_ctx = calculate_checksum.then(|| Hasher::new(primitives, HashKind::Sha256));

    while !old.is_empty() || !new.is_empty() {
        let mut pick_from_old = !old.is_empty();
        if pick_from_old && !new.is_empty() {
            let old_prefix = first_prefix(old, prefix_size);
            let add_prefix = first_prefix(new, prefix_size);
            if old_prefix == add_prefix {
                return SbStoreUpdateResult::AdditionsHasExistingPrefixFailure;
            }
            pick_from_old = old_prefix < add_prefix;
        }

        if pick_from_old {
            // Should this index be removed?
            let removal = raw_removals
                .and_then(|removals| removals.get(removals_pos))
                .map(|removal| removal.as_index());
            if removal == Some(total_picked_from_old) {
                old = &old[prefix_size..];
                total_picked_from_old = total_picked_from_old.wrapping_add(1);
                removals_pos += 1;
                continue;
            }

            // We can only scan ahead up to the next removal index.
            let mut count = old.len() / prefix_size;
            if let Some(removal) = removal {
                count = count.min(removal.wrapping_sub(total_picked_from_old) as usize);
            }

            // Determine how many prefixes can be taken in a row, by scanning ahead.
            if !new.is_empty() {
                let add_prefix = first_prefix(new, prefix_size);
                let window = old.get(..count * prefix_size).unwrap_or(old);
                count = count.min(get_skip_count(prefix_size, window, add_prefix));
            }
            assert!(count >= 1);

            let (to_append, rest) = old.split_at(count * prefix_size);
            old = rest;
            out_container.append(prefix_size, to_append);
            if let Some(ctx) = checksum_ctx.as_mut() {
                ctx.update(to_append);
            }
            total_picked_from_old = total_picked_from_old.wrapping_add(count as u32);
            continue;
        }

        // Picking from `new`.
        let mut count = new.len() / prefix_size;
        if !old.is_empty() {
            let old_prefix = first_prefix(old, prefix_size);
            count = count.min(get_skip_count(prefix_size, new, old_prefix));
        }
        assert!(count >= 1);

        let (to_append, rest) = new.split_at(count * prefix_size);
        new = rest;
        out_container.append(prefix_size, to_append);
        if let Some(ctx) = checksum_ctx.as_mut() {
            ctx.update(to_append);
        }
    }

    if raw_removals.is_some_and(|removals| removals_pos < removals.len()) {
        return SbStoreUpdateResult::RemovalsIndexTooLargeFailure;
    }

    if let Some(mut ctx) = checksum_ctx {
        let mut checksum = [0u8; SHA256_SIZE];
        ctx.finish(&mut checksum);
        if expected_checksum != checksum.as_slice() {
            return SbStoreUpdateResult::ChecksumMismatchFailure;
        }
    }

    SbStoreUpdateResult::Success
}

/// A store file format that a store writes to disk, V4 or V5.
pub trait StoreFileFormat: Message {
    /// `SBStoreFileFormat(file_format)`: the file format, for the containers.
    fn wrap_file_format(&mut self) -> SbStoreFileFormat<'_>;
}

impl StoreFileFormat for V4StoreFileFormat {
    fn wrap_file_format(&mut self) -> SbStoreFileFormat<'_> {
        SbStoreFileFormat::from_v4(self)
    }
}

impl StoreFileFormat for V5StoreFileFormat {
    fn wrap_file_format(&mut self) -> SbStoreFileFormat<'_> {
        SbStoreFileFormat::from_v5(self)
    }
}

/// `SBStore::TemporaryFileForFilename`: the name of the file that buffers the
/// data of `filename`, which is `filename` with `_new` appended.
pub fn temporary_file_for_filename(filename: &Path) -> PathBuf {
    let mut name = filename.as_os_str().to_owned();
    name.push("_new");
    PathBuf::from(name)
}

/// Writes the container and the file format to a temporary file. The
/// container's write session is alive until the file is written.
fn serialize_to_temporary_file<F, C>(
    new_filename: &Path,
    file_format: &mut F,
    container: &mut C,
    set_file_metadata: impl FnOnce(&mut F),
) -> Result<i64, SbStoreWriteResult>
where
    F: StoreFileFormat,
    C: HashPrefixContainer + ?Sized,
{
    let write_session: Option<Box<dyn WriteSession>> = {
        let mut sb_file_format = file_format.wrap_file_format();
        container.write_to_disk(&mut sb_file_format)
    };
    let Some(_write_session) = write_session else {
        return Err(SbStoreWriteResult::UnexpectedWriteFailure);
    };

    set_file_metadata(file_format);
    let mut output_stream = BaseFileOutputStream::new(new_filename);
    // `SerializeToZeroCopyStream` fails if a required field is missing.
    let serialized = file_format.is_initialized()
        && {
            let bytes = file_format.encode();
            output_stream.write_bytes(&bytes)
        }
        && output_stream.flush();
    if !serialized {
        return Err(SbStoreWriteResult::UnexpectedBytesWrittenFailure);
    }
    Ok(output_stream.byte_count())
}

/// `SBStore::WriteToDiskLoop`: writes the file format to a temporary file, and
/// renames it to `store_path`. Returns the size of the written file, with the
/// hash files. On error, `cleanup_on_error` removes the temporary file.
///
/// `set_file_metadata` sets the magic number and the version, and
/// `get_hash_files_size` returns the total size of the hash files.
pub fn write_to_disk_loop<F, C>(
    store_path: &Path,
    file_format: &mut F,
    container: &mut C,
    set_file_metadata: impl FnOnce(&mut F),
    cleanup_on_error: impl FnOnce(&Path),
    get_hash_files_size: impl FnOnce() -> i64,
) -> Result<i64, SbStoreWriteResult>
where
    F: StoreFileFormat,
    C: HashPrefixContainer + ?Sized,
{
    // Write to a temporary file first, and rename it at the end.
    let new_filename = temporary_file_for_filename(store_path);
    let result =
        serialize_to_temporary_file(&new_filename, file_format, container, set_file_metadata)
            .and_then(|written| {
                if fs::rename(&new_filename, store_path).is_err() {
                    Err(SbStoreWriteResult::UnableToRenameFailure)
                } else {
                    Ok(written)
                }
            });
    match result {
        Ok(written) => Ok(written + get_hash_files_size()),
        Err(error) => {
            cleanup_on_error(&new_filename);
            Err(error)
        }
    }
}

/// `SBStore::CleanupExtraFiles`: deletes the files of `store_path` that are not
/// in `paths_in_use`. The files are those named `{store name}.*` in its
/// directory.
pub fn cleanup_extra_files(store_path: &Path, paths_in_use: &BTreeSet<PathBuf>) {
    let directory = match store_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let Some(base_name) = store_path.file_name() else {
        return;
    };
    let pattern = format!("{}.*", base_name.to_string_lossy());
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|file_type| file_type.is_file()) {
            continue;
        }
        let name = entry.file_name();
        if !match_pattern(name.to_string_lossy().as_bytes(), pattern.as_bytes()) {
            continue;
        }
        let path = directory.join(&name);
        if !paths_in_use.contains(&path) {
            let _ignored = fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use chromium_base::time::TimeDelta;
    use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_DatabaseInfo_StoreInfo as StoreInfo;

    use super::*;
    use crate::task_runner::current_default;

    /// A store with no contents, for the parts of `SbStore` that are not
    /// virtual in the C++.
    struct TestStore {
        base: SbStoreBase,
    }

    impl SbStore for TestStore {
        fn base(&self) -> &SbStoreBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut SbStoreBase {
            &mut self.base
        }

        fn get_paths_in_use(&self) -> Vec<PathBuf> {
            Vec::new()
        }

        fn reset(&mut self) {}

        fn verify_checksum(&mut self) -> bool {
            true
        }

        fn apply_update(
            &mut self,
            _response: Box<SbUpdateResponse>,
            _runner: Rc<dyn SequencedTaskRunner>,
            _callback: UpdatedStoreReadyCallback,
        ) {
        }

        fn get_matching_hash_prefix(&mut self, _full_hash: &[u8]) -> HashPrefixStr {
            HashPrefixStr::new()
        }

        fn get_store_state(&self) -> &[u8] {
            &[]
        }

        fn get_metric_prefix(&self) -> String {
            "SafeBrowsing.Test".to_owned()
        }
    }

    fn collect(store: &TestStore) -> StoreInfo {
        let mut store_info = StoreInfo::default();
        store.collect_store_info(&mut store_info);
        store_info
    }

    #[test]
    fn null_last_apply_update_time_is_not_reported() {
        let store = TestStore {
            base: SbStoreBase::new(current_default(), Path::new("/p/Test.store"), 7),
        };
        let store_info = collect(&store);
        // The C++ `InMillisecondsSinceUnixEpoch()` of a null time is 0, which
        // `CollectStoreInfo` does not report.
        assert_eq!(store_info.last_apply_update_time_millis, None);
        assert_eq!(store_info.file_size_bytes, Some(7));
    }

    #[test]
    fn last_apply_update_time_is_reported_in_milliseconds() {
        let mut store = TestStore {
            base: SbStoreBase::new(current_default(), Path::new("/p/Test.store"), 0),
        };
        store.base.last_apply_update_time_millis = Time::UNIX_EPOCH + TimeDelta::from_millis(1234);
        let store_info = collect(&store);
        assert_eq!(store_info.last_apply_update_time_millis, Some(1234));
    }
}
