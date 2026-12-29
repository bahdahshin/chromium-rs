// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v5_store.{h,cc}`.
//!
//! `V5Store` is the Safe Browsing store of the V5 protocol. It keeps the hash
//! prefixes in a [`HashPrefixList`], reads them from disk, applies updates,
//! and migrates the V4 store files of the same list when they are found.
//!
//! Differences from the C++:
//! - The crypto calls take the [`Primitives`] that the store is created with.
//!   The C++ uses the BoringSSL functions directly.
//! - `ApplyUpdate` posts the callback as the C++ does. Its work is done by
//!   [`V5Store::apply_update_to_new_store`], which returns the new store as a
//!   concrete `V5Store`, so that tests can read the store's contents. The
//!   callback gets the store as an `SbStorePtr`.
//! - The version is kept as the bytes of the proto. Only the
//!   store information for the debugging page shows it as text.
//! - The `WriteToDisk` cleanup and the size of the hash file are done by the
//!   caller of [`write_to_disk_loop`], after it returns. The files and the
//!   counts are the same as in the C++ cleanup.
//! - `ElapsedTimer` and `Time::Now()` are the standard library's clocks.

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::safe_browsing::core::browser::db::v4_store::V4StoreFileFormat;
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::HashList;
use chromium_proto::components::safe_browsing::core::common::proto::v5_store::{
    Checksum, ListDetails, V5HashFile, V5StoreFileFormat,
};
use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_DatabaseInfo_StoreInfo as StoreInfo;
use chromium_proto::wire::Message;
use components_safe_browsing_s1::sb_store_file_format::SbStoreFileFormat;
use components_safe_browsing_s1::v5_hash_list_rice_decoder::{decode_additions, decode_removals};
use components_safe_browsing_s1::v5_rice::V5DecodeResult;
use components_safe_browsing_s4::sb_protocol_manager_util::{
    get_chrome_ext_malware_id, get_uma_suffix_for_store, get_url_csd_allowlist_id, HashPrefixStr,
    ListInfo, PrefixSize,
};
use components_safe_browsing_s6::crx_id_util::id_is_valid;
use components_safe_browsing_s6::hash_prefix_container::{
    get_path as get_hash_file_path, HashPrefixContainer, DEFAULT_BUFFER_SIZE,
};
use components_safe_browsing_s6::histograms::histograms;
use components_safe_browsing_s6::sb_store::{
    extension_id_to_hash, merge_update_loop, parse_and_validate_v4_store_file_format,
    parse_and_validate_v5_store_file_format, write_to_disk_loop, SafeBrowsingUpdateCategory,
    SbStore, SbStoreBase, SbStoreDeleter, SbStoreFactory, SbStorePtr, SbStoreUpdateResult,
    SbStoreWriteResult, SbUpdateResponse, StoreReadResult, UpdatedStoreReadyCallback,
    V5StoreReadResult, FILE_MAGIC, V5_FILE_VERSION,
};
use components_safe_browsing_s6::task_runner::SequencedTaskRunner;
use components_variations_s4::hash_prefix_list::{HashPrefixList, V5ApplyUpdateResult};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;

/// `kApplyUpdate`.
const APPLY_UPDATE: &str = ".ApplyUpdate";
/// `kResult`.
const RESULT: &str = ".Result";
/// The suffix of the store files of the V5 protocol, which the SBStore
/// histograms drop.
const V5_SUFFIX: &str = "_v5";
/// The size of a SHA-256 digest.
const SHA256_SIZE: usize = 32;

/// `V4ToV5MigrationResult`: the results of the migration attempt from V4 to
/// V5. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum V4ToV5MigrationResult {
    /// The disk is already in V5 format (migration not needed).
    DiskAlreadyV5 = 0,
    /// The migration from V4 to V5 completed successfully.
    V4ToV5MigrationSucceeded = 1,
    /// The V4 store file was not found on disk.
    V4StoreNotFound = 2,
    /// Failed to read or validate the V4 store file from disk.
    ReadV4Failed = 3,
    /// The V4 store file has multiple hash files, which is not supported.
    MultipleHashFilesFailure = 4,
    /// The prefix size in the V4 hash file does not match the expected V5
    /// prefix size.
    PrefixSizeMismatchFailure = 5,
    /// The referenced V4 hash file is missing from disk.
    HashFileMissingFailure = 6,
    /// Failed to rename or move the V4 hash file to the V5 path.
    RenameHashFileFailure = 7,
    /// Failed to write the new `V5StoreFileFormat` proto to disk.
    WriteV5FileFailure = 8,
    /// Failed to serialize the `V5StoreFileFormat` proto.
    ProtoSerializationFailure = 9,
    /// Failed to parse or validate the extension of the V4 hash file.
    ExtensionParsingFailure = 10,
    /// Failed to rename the temporary V5 store file to the final path.
    RenameV5StoreFileFailure = 11,
    /// The migration was ineligible, and wiping V4 failed.
    StoreIneligibleWipeFailed = 12,
    /// The migration was ineligible, and wiping V4 succeeded.
    StoreIneligibleWipeSucceeded = 13,
    /// Failed to migrate the extensions blocklist, because of a conversion or
    /// write failure.
    ExtensionBlocklistMigrationFailed = 14,
}

/// `ConvertExtensionBlocklistV4ToV5Result`: the results of converting the
/// extensions blocklist from V4 to V5. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConvertExtensionBlocklistV4ToV5Result {
    /// The conversion completed successfully.
    Success = 0,
    /// Failed to read the V4 hash file.
    ReadV4Failed = 1,
    /// The V4 hash file size was not a multiple of 32 bytes.
    InvalidFileSize = 2,
    /// An extension ID in the V4 hash file was invalid.
    InvalidExtensionId = 3,
    /// Failed to write the converted V5 hash file.
    WriteV5Failed = 4,
    /// The checksum of the V4 store did not match the V4 data on disk.
    V4ChecksumMismatch = 5,
}

/// `V5StoreWriteResult`: the failures of writing the file to disk after an
/// update is applied. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum V5StoreWriteResult {
    /// No errors.
    WriteSuccess = 0,
    /// An unexpected error occurred while writing the file.
    UnexpectedWriteFailure = 1,
    /// The number of bytes written to disk differs from the size of the proto.
    UnexpectedBytesWrittenFailure = 2,
    /// Renaming the temporary file to the store file failed.
    UnableToRenameFailure = 3,
}

/// `base::Time::Now()`: the wall clock, in microseconds since the Unix epoch.
fn time_now() -> Time {
    let micros = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since_epoch| since_epoch.as_micros() as i64)
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// The duration of `elapsed`, as the histograms record it: microseconds.
fn micros_of(elapsed: std::time::Duration) -> i64 {
    i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX)
}

/// `base::DeleteFile`: deletes `path`. A file that does not exist counts as
/// deleted, as the C++ does.
fn delete_file(path: &Path) -> bool {
    // An empty directory is removed, as the C++ `DeleteFile` does for a
    // directory that is not recursive. A directory that is not empty is not.
    let is_directory = fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir());
    let result = if is_directory {
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    };
    match result {
        Ok(()) => true,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// The path of the temporary file that a migration writes first. It is
/// `store_path` with `.tmp` added.
fn temporary_path_for_migration(store_path: &Path) -> PathBuf {
    let mut name = store_path.as_os_str().to_owned();
    name.push(".tmp");
    PathBuf::from(name)
}

/// `RecordStoreReadResult`.
fn record_store_read_result(result: V5StoreReadResult) {
    histograms().record("SafeBrowsing.V5StoreRead.Result", result as i64);
    histograms().record(
        "SafeBrowsing.SBStoreRead.Success",
        i64::from(result == V5StoreReadResult::ReadSuccess),
    );
}

/// `RecordEnumWithAndWithoutSuffix`: records `value` under `metric` and under
/// `metric` with the suffix of the store.
fn record_enum_with_and_without_suffix(metric: &str, value: i64, file_path: &Path) {
    histograms().record(&format!("{metric}{RESULT}"), value);
    let suffix = get_uma_suffix_for_store(file_path);
    histograms().record(&format!("{metric}{RESULT}{suffix}"), value);
}

/// `RecordApplyUpdateResult`.
fn record_apply_update_result(base_metric: &str, result: V5ApplyUpdateResult, file_path: &Path) {
    record_enum_with_and_without_suffix(
        &format!("{base_metric}{APPLY_UPDATE}"),
        result as i64,
        file_path,
    );
}

/// `RecordUpdateCategory`.
fn record_update_category(category: SafeBrowsingUpdateCategory, file_path: &Path) {
    let suffix = get_uma_suffix_for_store(file_path);
    let category = category as i64;
    histograms().record("SafeBrowsing.V5Update.Category", category);
    histograms().record(&format!("SafeBrowsing.V5Update.Category{suffix}"), category);

    // Trim _v5 from the end of the metric for the SB histograms so they match
    // V4.
    let sb_store_suffix = suffix.strip_suffix(V5_SUFFIX).unwrap_or(suffix.as_str());
    histograms().record("SafeBrowsing.SBUpdate.Category", category);
    histograms().record(
        &format!("SafeBrowsing.SBUpdate.Category{sb_store_suffix}"),
        category,
    );
}

/// `RecordApplyUpdateDuration`.
fn record_apply_update_duration(base_metric: &str, elapsed: std::time::Duration) {
    histograms().record(
        &format!("{base_metric}.ApplyUpdateDuration"),
        micros_of(elapsed),
    );
}

/// `RecordDecodeRemovalsResult`.
fn record_decode_removals_result(base_metric: &str, result: V5DecodeResult, file_path: &Path) {
    record_enum_with_and_without_suffix(
        &format!("{base_metric}.DecodeRemovals"),
        result as i64,
        file_path,
    );
}

/// `RecordRemovalsHashesCount`.
fn record_removals_hashes_count(base_metric: &str, count: usize, file_path: &Path) {
    let metric = format!("{base_metric}.RemovalsHashesCount");
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    histograms().record(&metric, count);
    let suffix = get_uma_suffix_for_store(file_path);
    histograms().record(&format!("{metric}{suffix}"), count);
}

/// `RecordDecodeAdditionsResult`.
fn record_decode_additions_result(base_metric: &str, result: V5DecodeResult, file_path: &Path) {
    record_enum_with_and_without_suffix(
        &format!("{base_metric}.DecodeAdditions"),
        result as i64,
        file_path,
    );
}

/// `RecordAdditionsHashesCount`.
fn record_additions_hashes_count(base_metric: &str, count: usize, file_path: &Path) {
    // The C++ custom counts have buckets, and a maximum that depends on whether
    // the update is full. The samples are recorded as they are here.
    let metric = format!("{base_metric}.AdditionsHashesCount");
    let suffix = get_uma_suffix_for_store(file_path);
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    histograms().record(&metric, count);
    histograms().record(&format!("{metric}{suffix}"), count);
}

/// `RecordMigrationTime`.
fn record_migration_time(elapsed: std::time::Duration, store_path: &Path) {
    let suffix = get_uma_suffix_for_store(store_path);
    histograms().record(
        &format!("SafeBrowsing.V5Store.V4ToV5Migration.TimeTaken{suffix}"),
        micros_of(elapsed),
    );
}

/// `RecordStoreWriteResult`.
fn record_store_write_result(result: V5StoreWriteResult) {
    histograms().record("SafeBrowsing.V5StoreWrite.Result", result as i64);
}

/// `V5ApplyUpdateResultToDebuggingString`: the name of the result, for the
/// debugging page.
fn v5_apply_update_result_to_debugging_string(result: V5ApplyUpdateResult) -> &'static str {
    match result {
        V5ApplyUpdateResult::Unknown => "kUnknown",
        V5ApplyUpdateResult::Success => "kSuccess",
        V5ApplyUpdateResult::MmapFailure => "kMmapFailure",
        V5ApplyUpdateResult::FileSizeNotMultipleOfPrefixSize => "kFileSizeNotMultipleOfPrefixSize",
        V5ApplyUpdateResult::ChecksumMismatchFailure => "kChecksumMismatchFailure",
        V5ApplyUpdateResult::RiceDecodingAdditionsFailure => "kRiceDecodingAdditionsFailure",
        V5ApplyUpdateResult::RiceDecodingRemovalsFailure => "kRiceDecodingRemovalsFailure",
        V5ApplyUpdateResult::AdditionsHasExistingPrefixFailure => {
            "kAdditionsHasExistingPrefixFailure"
        }
        V5ApplyUpdateResult::RemovalsIndexTooLargeFailure => "kRemovalsIndexTooLargeFailure",
        V5ApplyUpdateResult::WriteFailure => "kWriteFailure",
    }
}

/// `V5Store`: the store of one list of the V5 protocol.
pub struct V5Store {
    base: SbStoreBase,
    /// The crypto calls of the store.
    primitives: Rc<dyn Primitives>,
    /// `hash_prefix_list_`: the sorted hash prefixes, in one file.
    hash_prefix_list: HashPrefixList,
    /// `prefix_size_`: the expected prefix size for the hash prefixes.
    prefix_size: PrefixSize,
    /// `v4_store_path_`: the path of the corresponding V4 store file.
    v4_store_path: PathBuf,
    /// `is_eligible_for_migration_`: whether the store may migrate its V4
    /// disk format to V5.
    is_eligible_for_migration: bool,
    /// `is_extensions_blocklist_`: whether the store is the extensions
    /// blocklist.
    is_extensions_blocklist: bool,
    /// `version_`: the version as returned by the server in the last applied
    /// update. The bytes are kept as the proto has them.
    version: Vec<u8>,
    /// `expected_checksum_`: the checksum as read from the disk. It is cleared
    /// if the store is invalid, and replaced when an update has a checksum.
    expected_checksum: Vec<u8>,
    /// `last_apply_update_result_`.
    last_apply_update_result: V5ApplyUpdateResult,
    /// `is_first_update_after_v4_migration_`: true if the store was migrated
    /// from V4 and no update has been applied since.
    is_first_update_after_v4_migration: bool,
    /// `is_new_database_`: true if no store existed on disk at startup and no
    /// update has been applied yet.
    is_new_database: bool,
    /// `checks_attempted_`: the number of database checks against this store.
    checks_attempted: usize,
}

impl V5Store {
    /// `kFileMagic`.
    pub const FILE_MAGIC: u32 = FILE_MAGIC;
    /// `kV5FileVersion`.
    pub const V5_FILE_VERSION: u32 = V5_FILE_VERSION;

    /// `V5Store(task_runner, store_path, prefix_size, v4_store_path,
    /// is_eligible_for_v4_to_v5_disk_migration, is_extensions_blocklist)`.
    /// The constructor does not read the store file from disk.
    pub fn new(
        task_runner: Rc<dyn SequencedTaskRunner>,
        primitives: Rc<dyn Primitives>,
        store_path: &Path,
        prefix_size: PrefixSize,
        v4_store_path: &Path,
        is_eligible_for_v4_to_v5_disk_migration: bool,
        is_extensions_blocklist: bool,
    ) -> Self {
        let hash_prefix_list = HashPrefixList::new(
            store_path,
            prefix_size,
            Some(task_runner.clone()),
            DEFAULT_BUFFER_SIZE,
        );
        Self {
            base: SbStoreBase::new(task_runner, store_path, 0),
            primitives,
            hash_prefix_list,
            prefix_size,
            v4_store_path: v4_store_path.to_path_buf(),
            is_eligible_for_migration: is_eligible_for_v4_to_v5_disk_migration,
            is_extensions_blocklist,
            version: Vec::new(),
            expected_checksum: Vec::new(),
            last_apply_update_result: V5ApplyUpdateResult::Unknown,
            is_first_update_after_v4_migration: false,
            is_new_database: false,
            checks_attempted: 0,
        }
    }

    /// Sets the size of the existing file on disk, which the constructor of
    /// `SBStore` takes as `old_file_size`. The size is reported even if writing
    /// the new file fails after an update.
    pub fn with_old_file_size(mut self, old_file_size: i64) -> Self {
        self.base.file_size = old_file_size;
        self
    }

    /// `version()`: the version as the bytes of the store.
    pub fn version(&self) -> &[u8] {
        &self.version
    }

    /// `Initialize()`: reads the store file from disk and populates the
    /// in-memory hash prefixes.
    ///
    /// # Panics
    ///
    /// Panics if the store already has a version, as the C++ `CHECK` does.
    pub fn initialize(&mut self) {
        assert!(self.version.is_empty(), "the store is initialized twice");
        let store_read_result = self.read_from_disk();
        self.base.has_valid_data = store_read_result == V5StoreReadResult::ReadSuccess;
        record_store_read_result(store_read_result);
    }

    /// `ReadFromDisk()`: reads the state of the store from the file on disk,
    /// attempting migration from V4 if it is needed.
    fn read_from_disk(&mut self) -> V5StoreReadResult {
        assert!(self.base.task_runner.runs_tasks_in_current_sequence());

        let migration_result = self.attempt_v4_to_v5_migration();
        histograms().record(
            "SafeBrowsing.V5Store.V4ToV5MigrationResult",
            migration_result as i64,
        );

        if migration_result == V4ToV5MigrationResult::V4StoreNotFound {
            self.is_new_database = true;
        } else if migration_result != V4ToV5MigrationResult::DiskAlreadyV5 {
            self.is_first_update_after_v4_migration = true;
        }

        match migration_result {
            V4ToV5MigrationResult::DiskAlreadyV5
            | V4ToV5MigrationResult::V4ToV5MigrationSucceeded => self.read_from_disk_internal(),
            V4ToV5MigrationResult::StoreIneligibleWipeSucceeded => {
                V5StoreReadResult::V4ToV5MigrationWipedSuccessfully
            }
            V4ToV5MigrationResult::V4StoreNotFound => V5StoreReadResult::FileOpenFailure,
            V4ToV5MigrationResult::ReadV4Failed
            | V4ToV5MigrationResult::MultipleHashFilesFailure
            | V4ToV5MigrationResult::PrefixSizeMismatchFailure
            | V4ToV5MigrationResult::HashFileMissingFailure
            | V4ToV5MigrationResult::RenameHashFileFailure
            | V4ToV5MigrationResult::WriteV5FileFailure
            | V4ToV5MigrationResult::ProtoSerializationFailure
            | V4ToV5MigrationResult::ExtensionParsingFailure
            | V4ToV5MigrationResult::RenameV5StoreFileFailure
            | V4ToV5MigrationResult::StoreIneligibleWipeFailed
            | V4ToV5MigrationResult::ExtensionBlocklistMigrationFailed => {
                V5StoreReadResult::V4ToV5MigrationFailure
            }
        }
    }

    /// `AttemptV4ToV5Migration()`: migrates the store from V4 to V5 if it is
    /// eligible and needed.
    ///
    /// # Panics
    ///
    /// Panics if the V4 store path is empty, as the C++ `CHECK` does.
    fn attempt_v4_to_v5_migration(&mut self) -> V4ToV5MigrationResult {
        assert!(self.base.task_runner.runs_tasks_in_current_sequence());
        assert!(!self.v4_store_path.as_os_str().is_empty());

        if self.base.store_path.exists() {
            return V4ToV5MigrationResult::DiskAlreadyV5;
        }
        if !self.v4_store_path.exists() {
            return V4ToV5MigrationResult::V4StoreNotFound;
        }

        let timer = Instant::now();
        let result = if self.is_eligible_for_migration {
            let v4_store_path = self.v4_store_path.clone();
            self.migrate_from_v4(&v4_store_path)
        } else {
            let wipe_succeeded = self.wipe_v4_store(&self.v4_store_path.clone());
            if wipe_succeeded {
                V4ToV5MigrationResult::StoreIneligibleWipeSucceeded
            } else {
                V4ToV5MigrationResult::StoreIneligibleWipeFailed
            }
        };
        record_migration_time(timer.elapsed(), &self.base.store_path);
        result
    }

    /// `ReadFromDiskInternal()`: reads the V5 store file directly.
    fn read_from_disk_internal(&mut self) -> V5StoreReadResult {
        assert!(self.base.task_runner.runs_tasks_in_current_sequence());

        let mut file_format = V5StoreFileFormat::default();
        let mut file_size: i64 = 0;
        let validation_result = parse_and_validate_v5_store_file_format(
            &self.base.store_path,
            &mut file_format,
            Some(&mut file_size),
        );
        if validation_result != V5StoreReadResult::ReadSuccess {
            return validation_result;
        }

        let apply_update_result = self
            .hash_prefix_list
            .read_from_disk(&SbStoreFileFormat::from_v5(&mut file_format));
        self.last_apply_update_result = apply_update_result;

        if apply_update_result != V5ApplyUpdateResult::Success {
            self.hash_prefix_list.clear();
            // The success case is logged within `verify_checksum`.
            record_apply_update_result(
                "SafeBrowsing.V5ReadFromDisk",
                apply_update_result,
                &self.base.store_path,
            );
            return V5StoreReadResult::HashPrefixListGenerationFailure;
        }

        let list_details = file_format.list_details();
        if list_details.has_version() {
            self.version = list_details.version().to_vec();
        }
        if list_details.has_checksum() && list_details.checksum().has_sha256() {
            self.expected_checksum = list_details.checksum().sha256().to_vec();
        }

        // Update the file size now, because the file was parsed correctly.
        self.base.file_size = file_size;
        if list_details.has_hash_file() {
            let hash_file_size =
                i64::try_from(list_details.hash_file().file_size()).unwrap_or(i64::MAX);
            self.base.file_size = self.base.file_size.saturating_add(hash_file_size);
        }

        V5StoreReadResult::ReadSuccess
    }

    /// `MigrateFromV4(v4_store_path)`: performs the migration steps from the
    /// V4 store to V5. On failure, the V4 files and the V5 temporary files are
    /// deleted.
    fn migrate_from_v4(&mut self, v4_store_path: &Path) -> V4ToV5MigrationResult {
        let mut v4_file_format = V4StoreFileFormat::default();
        let mut v5_hash_file_path = PathBuf::new();
        let temp_store_path = temporary_path_for_migration(&self.base.store_path);

        let result = self.migrate_from_v4_steps(
            v4_store_path,
            &mut v4_file_format,
            &mut v5_hash_file_path,
            &temp_store_path,
        );

        if result != V4ToV5MigrationResult::V4ToV5MigrationSucceeded {
            // If the migration failed, wipe the V4 files and the attempted V5
            // temporary file.
            delete_file(v4_store_path);
            for hash_file in &v4_file_format.hash_files {
                delete_file(&get_hash_file_path(v4_store_path, hash_file.extension()));
            }
            if !v5_hash_file_path.as_os_str().is_empty() {
                delete_file(&v5_hash_file_path);
            }
            delete_file(&temp_store_path);
        }
        result
    }

    /// The steps of [`Self::migrate_from_v4`]. The files that the steps create
    /// or read are returned through the arguments, for the cleanup.
    fn migrate_from_v4_steps(
        &mut self,
        v4_store_path: &Path,
        v4_file_format: &mut V4StoreFileFormat,
        v5_hash_file_path: &mut PathBuf,
        temp_store_path: &Path,
    ) -> V4ToV5MigrationResult {
        // Parse and validate the existing V4 store file.
        let validation_result =
            parse_and_validate_v4_store_file_format(v4_store_path, v4_file_format, None);
        if validation_result != StoreReadResult::ReadSuccess {
            histograms().record(
                "SafeBrowsing.V5Store.V4ToV5Migration.V4ReadFailureReason",
                validation_result as i64,
            );
            return V4ToV5MigrationResult::ReadV4Failed;
        }

        // The V5 store supports only a single hash file.
        if v4_file_format.hash_files.len() > 1 {
            return V4ToV5MigrationResult::MultipleHashFilesFailure;
        }

        let mut v5_checksum: Option<Vec<u8>> = v4_file_format
            .list_update_response
            .as_ref()
            .and_then(|response| response.checksum.as_ref())
            .and_then(|checksum| checksum.sha256.clone());

        let mut v5_ext = String::new();
        let mut file_size: u64 = 0;

        // Handle the V4 hash file if it exists.
        if let [hash_file] = v4_file_format.hash_files.as_slice() {
            let v4_prefix_size = usize::try_from(hash_file.prefix_size()).ok();
            let expected_v4_prefix_size = if self.is_extensions_blocklist {
                32
            } else {
                self.prefix_size
            };
            if v4_prefix_size != Some(expected_v4_prefix_size) {
                return V4ToV5MigrationResult::PrefixSizeMismatchFailure;
            }
            let v4_hash_file_path = get_hash_file_path(v4_store_path, hash_file.extension());
            if !v4_hash_file_path.exists() {
                return V4ToV5MigrationResult::HashFileMissingFailure;
            }
            file_size = hash_file.file_size();

            // Extract the V5 extension (the timestamp part) from the V4
            // extension (prefix_timestamp).
            let v4_ext = hash_file.extension();
            let Some(underscore_pos) = v4_ext.find('_') else {
                return V4ToV5MigrationResult::ExtensionParsingFailure;
            };
            v5_ext = v4_ext[underscore_pos + 1..].to_owned();
            if v5_ext.is_empty() {
                return V4ToV5MigrationResult::ExtensionParsingFailure;
            }
            *v5_hash_file_path = get_hash_file_path(&self.base.store_path, &v5_ext);

            // Write to the new hash file.
            if self.is_extensions_blocklist {
                // For the extensions blocklist, migrate the 32-byte extension
                // IDs to 16-byte hashes into the V5 hash file, and delete the
                // V4 hash file.
                let result = self.convert_extensions_blocklist_from_v4_to_v5(
                    &v4_hash_file_path,
                    v5_hash_file_path,
                    v5_checksum.as_mut(),
                    &mut file_size,
                );
                histograms().record(
                    "SafeBrowsing.V5Store.ConvertExtensionBlocklistV4ToV5Result",
                    result as i64,
                );
                if result != ConvertExtensionBlocklistV4ToV5Result::Success {
                    return V4ToV5MigrationResult::ExtensionBlocklistMigrationFailed;
                }
                delete_file(&v4_hash_file_path);
            } else if fs::rename(&v4_hash_file_path, &*v5_hash_file_path).is_err() {
                // For the other blocklists, the V4 hash file is renamed to V5.
                return V4ToV5MigrationResult::RenameHashFileFailure;
            }
        }

        // Construct the new V5StoreFileFormat proto.
        let mut v5_file_format = V5StoreFileFormat {
            magic_number: Some(v4_file_format.magic_number()),
            file_version: Some(V5_FILE_VERSION),
            ..Default::default()
        };

        let mut list_details = ListDetails::default();
        let response = v4_file_format.list_update_response();
        if let Some(new_client_state) = response.new_client_state.as_ref() {
            list_details.version = Some(new_client_state.clone());
        }
        if let Some(checksum) = v5_checksum {
            list_details.checksum = Some(Checksum {
                sha256: Some(checksum),
                ..Default::default()
            });
        }
        if !v5_ext.is_empty() {
            list_details.hash_file = Some(V5HashFile {
                extension: Some(v5_ext),
                file_size: Some(file_size),
                ..Default::default()
            });
        }
        v5_file_format.list_details = Some(list_details);

        // Serialize and write the new V5 proto to disk.
        if !v5_file_format.is_initialized() {
            return V4ToV5MigrationResult::ProtoSerializationFailure;
        }
        if fs::write(temp_store_path, v5_file_format.encode()).is_err() {
            return V4ToV5MigrationResult::WriteV5FileFailure;
        }

        if fs::rename(temp_store_path, &self.base.store_path).is_err() {
            return V4ToV5MigrationResult::RenameV5StoreFileFailure;
        }

        // Delete the old V4 store file.
        delete_file(v4_store_path);

        V4ToV5MigrationResult::V4ToV5MigrationSucceeded
    }

    /// `WipeV4Store(v4_store_path)`: deletes the V4 store file and its hash
    /// files. Returns true if all of them are deleted.
    fn wipe_v4_store(&self, v4_store_path: &Path) -> bool {
        let mut v4_file_format = V4StoreFileFormat::default();
        let mut hash_delete_success = true;
        if parse_and_validate_v4_store_file_format(v4_store_path, &mut v4_file_format, None)
            == StoreReadResult::ReadSuccess
        {
            for hash_file in &v4_file_format.hash_files {
                let v4_hash_file_path = get_hash_file_path(v4_store_path, hash_file.extension());
                if !delete_file(&v4_hash_file_path) {
                    hash_delete_success = false;
                }
            }
        }
        let store_delete_success = delete_file(v4_store_path);
        hash_delete_success && store_delete_success
    }

    /// `ConvertExtensionsBlocklistFromV4ToV5`: converts the V4 hash file of
    /// the extensions blocklist, whose entries are 32-character IDs, to the
    /// 16-byte hashes of V5. `checksum_sha256`, if given, is checked against the
    /// V4 data, and replaced with the checksum of the V5 data. `file_size`
    /// receives the size of the V5 data.
    fn convert_extensions_blocklist_from_v4_to_v5(
        &self,
        v4_hash_file_path: &Path,
        v5_hash_file_path: &Path,
        checksum_sha256: Option<&mut Vec<u8>>,
        file_size: &mut u64,
    ) -> ConvertExtensionBlocklistV4ToV5Result {
        let Ok(v4_data) = fs::read(v4_hash_file_path) else {
            return ConvertExtensionBlocklistV4ToV5Result::ReadV4Failed;
        };

        let mut checksum_duration = std::time::Duration::ZERO;

        // Verify the V4 checksum if it is given and not empty. The migration
        // does not fail when the checksum is missing, because
        // `V4Store::VerifyChecksum` allows that.
        let expected_checksum = checksum_sha256
            .as_ref()
            .map(|checksum| checksum.as_slice())
            .filter(|checksum| !checksum.is_empty());
        if let Some(expected) = expected_checksum {
            let timer = Instant::now();
            let calculated_checksum = sha256(self.primitives.as_ref(), &v4_data);
            checksum_duration += timer.elapsed();
            if expected.len() != SHA256_SIZE || expected != calculated_checksum.as_slice() {
                return ConvertExtensionBlocklistV4ToV5Result::V4ChecksumMismatch;
            }
        }
        if v4_data.len() % 32 != 0 {
            return ConvertExtensionBlocklistV4ToV5Result::InvalidFileSize;
        }
        let mut v5_hash_data: Vec<u8> = Vec::with_capacity(v4_data.len() / 2);
        for id in v4_data.chunks_exact(32) {
            if !id_is_valid(id) {
                return ConvertExtensionBlocklistV4ToV5Result::InvalidExtensionId;
            }
            v5_hash_data.extend_from_slice(&extension_id_to_hash(id));
        }
        if fs::write(v5_hash_file_path, &v5_hash_data).is_err() {
            return ConvertExtensionBlocklistV4ToV5Result::WriteV5Failed;
        }
        *file_size = v5_hash_data.len() as u64;

        if let Some(checksum) = checksum_sha256 {
            if !checksum.is_empty() {
                let timer = Instant::now();
                let v5_checksum = sha256(self.primitives.as_ref(), &v5_hash_data);
                checksum_duration += timer.elapsed();
                checksum.clear();
                checksum.extend_from_slice(&v5_checksum);
                histograms().record(
                    "SafeBrowsing.V5Store.ConvertExtensionBlocklistV4ToV5.ChecksumDuration",
                    micros_of(checksum_duration),
                );
            }
        }

        ConvertExtensionBlocklistV4ToV5Result::Success
    }

    /// `VerifyChecksumInternal()`: whether the checksum of the prefixes matches
    /// the expected one.
    ///
    /// # Panics
    ///
    /// Panics if the list has more than one prefix size, as the C++ `CHECK`
    /// does.
    fn verify_checksum_internal(&self) -> bool {
        let map_view = self.hash_prefix_list.view();
        assert!(map_view.len() <= 1);
        let data_for_checksum: &[u8] = match map_view.values().next() {
            Some(prefixes) if !prefixes.is_empty() => prefixes,
            _ => &[],
        };
        let checksum = sha256(self.primitives.as_ref(), data_for_checksum);
        self.expected_checksum.as_slice() == checksum.as_slice()
    }

    /// `WriteToDisk()`: writes the hash prefixes to disk as a V5StoreFileFormat
    /// proto, and renames the file to the store path.
    fn write_to_disk(&mut self) -> V5StoreWriteResult {
        let mut file_format = V5StoreFileFormat::default();
        let version = self.version.clone();
        let expected_checksum = self.expected_checksum.clone();
        let store_path = self.base.store_path.clone();

        let written = write_to_disk_loop(
            &store_path,
            &mut file_format,
            &mut self.hash_prefix_list,
            |file_format: &mut V5StoreFileFormat| {
                file_format.magic_number = Some(FILE_MAGIC);
                file_format.file_version = Some(V5_FILE_VERSION);
                let list_details = file_format
                    .list_details
                    .get_or_insert_with(Default::default);
                list_details.version = Some(version);
                if !expected_checksum.is_empty() {
                    list_details.checksum = Some(Checksum {
                        sha256: Some(expected_checksum),
                        ..Default::default()
                    });
                }
            },
            |temp_file: &Path| {
                // The cleanup of the C++: the temporary file is deleted. The
                // list and the hash file are released by the caller, after the
                // loop returns, since the loop holds the list.
                delete_file(temp_file);
            },
            || 0,
        );

        match written {
            Ok(written) => {
                // The size of the hash file is added to the size of the file,
                // as `get_hash_files_size` does in the C++.
                let hash_files_size = if file_format.list_details().has_hash_file() {
                    i64::try_from(file_format.list_details().hash_file().file_size())
                        .unwrap_or(i64::MAX)
                } else {
                    0
                };
                self.base.file_size = written.saturating_add(hash_files_size);
                V5StoreWriteResult::WriteSuccess
            }
            Err(error) => {
                // Clear the list to release any memory-mapped files. This is
                // needed on Windows, where open or mapped files cannot be
                // deleted. Then delete the hash file of the failed write.
                self.hash_prefix_list.clear();
                if file_format.list_details().has_hash_file() {
                    delete_file(&get_hash_file_path(
                        &store_path,
                        file_format.list_details().hash_file().extension(),
                    ));
                }
                match error {
                    SbStoreWriteResult::UnexpectedBytesWrittenFailure => {
                        V5StoreWriteResult::UnexpectedBytesWrittenFailure
                    }
                    SbStoreWriteResult::UnexpectedWriteFailure => {
                        V5StoreWriteResult::UnexpectedWriteFailure
                    }
                    SbStoreWriteResult::UnableToRenameFailure => {
                        V5StoreWriteResult::UnableToRenameFailure
                    }
                }
            }
        }
    }

    /// `ProcessUpdate(response, metric, old_prefixes_list)`:
    /// decodes the update, and merges its additions and removals into the
    /// old prefixes.
    ///
    /// # Panics
    ///
    /// Panics if the additions are not a multiple of the prefix size, as the
    /// C++ `CHECK_EQ` does.
    fn process_update(
        &mut self,
        response: &HashList,
        metric: &str,
        old_prefixes_list: &[u8],
    ) -> V5ApplyUpdateResult {
        // Decode the removals.
        let mut removals: Vec<u32> = Vec::new();
        let decode_removals_result = decode_removals(response, &mut removals);
        record_decode_removals_result(metric, decode_removals_result, &self.base.store_path);
        if decode_removals_result != V5DecodeResult::Success {
            return V5ApplyUpdateResult::RiceDecodingRemovalsFailure;
        }
        record_removals_hashes_count(metric, removals.len(), &self.base.store_path);

        // Decode the additions.
        let mut additions: Vec<u8> = Vec::new();
        let decode_additions_result = decode_additions(response, &mut additions);
        record_decode_additions_result(metric, decode_additions_result, &self.base.store_path);
        if decode_additions_result != V5DecodeResult::Success {
            return V5ApplyUpdateResult::RiceDecodingAdditionsFailure;
        }
        record_additions_hashes_count(
            metric,
            additions.len().checked_div(self.prefix_size).unwrap_or(0),
            &self.base.store_path,
        );

        // Merge the additions and removals into the existing list.
        assert_eq!(additions.len() % self.prefix_size, 0);

        if !response.sha256_checksum.is_empty() {
            self.expected_checksum = response.sha256_checksum.clone();
        }
        // crbug.com/372395685: this can move into merging updates once the V4
        // implementation is deprecated.
        if self.expected_checksum.is_empty() {
            return V5ApplyUpdateResult::ChecksumMismatchFailure;
        }

        let result = merge_update_loop(
            self.primitives.as_ref(),
            self.prefix_size,
            old_prefixes_list,
            &additions,
            Some(removals.as_slice()),
            &self.expected_checksum,
            &mut self.hash_prefix_list,
        );

        match result {
            SbStoreUpdateResult::Success => {
                self.version = response.version.clone();
                V5ApplyUpdateResult::Success
            }
            SbStoreUpdateResult::AdditionsHasExistingPrefixFailure => {
                V5ApplyUpdateResult::AdditionsHasExistingPrefixFailure
            }
            SbStoreUpdateResult::RemovalsIndexTooLargeFailure => {
                V5ApplyUpdateResult::RemovalsIndexTooLargeFailure
            }
            SbStoreUpdateResult::ChecksumMismatchFailure => {
                V5ApplyUpdateResult::ChecksumMismatchFailure
            }
        }
    }

    /// `ApplyUpdateInternal(v5_response, metric)`: builds the new store with
    /// the update applied, and writes it to disk. Returns the new store, or the
    /// reason for the failure.
    fn apply_update_internal(
        &self,
        v5_response: &HashList,
        metric: &str,
    ) -> Result<V5Store, V5ApplyUpdateResult> {
        let mut new_store = V5Store::new(
            self.base.task_runner.clone(),
            self.primitives.clone(),
            &self.base.store_path,
            self.prefix_size,
            &self.v4_store_path,
            self.is_eligible_for_migration,
            self.is_extensions_blocklist,
        )
        .with_old_file_size(self.base.file_size);
        new_store.expected_checksum = self.expected_checksum.clone();

        let is_full_update = !v5_response.partial_update;
        let old_prefixes: &[u8] = if is_full_update {
            &[]
        } else {
            self.hash_prefix_list.get_raw_view()
        };
        let apply_update_result = new_store.process_update(v5_response, metric, old_prefixes);
        if apply_update_result != V5ApplyUpdateResult::Success {
            return Err(apply_update_result);
        }

        let write_result = new_store.write_to_disk();
        record_store_write_result(write_result);
        if write_result != V5StoreWriteResult::WriteSuccess {
            return Err(V5ApplyUpdateResult::WriteFailure);
        }

        let valid_result = new_store.hash_prefix_list.is_valid();
        if valid_result != V5ApplyUpdateResult::Success {
            return Err(valid_result);
        }

        new_store.base.has_valid_data = true;
        new_store.last_apply_update_result = valid_result;
        new_store.base.last_apply_update_time_millis = time_now();
        new_store.checks_attempted = self.checks_attempted;

        Ok(new_store)
    }

    /// The work of `ApplyUpdate` before the callback is posted: it records the
    /// update category, applies the update to a new store, and records the
    /// result and the duration. The new store is returned as a `V5Store`.
    ///
    /// # Panics
    ///
    /// Panics if the store is used on another sequence, as the C++ `CHECK`
    /// does.
    pub fn apply_update_to_new_store(
        &mut self,
        v5_response: Box<HashList>,
    ) -> Result<V5Store, V5ApplyUpdateResult> {
        assert!(self.base.task_runner.runs_tasks_in_current_sequence());
        let timer = Instant::now();

        let is_full_update = !v5_response.partial_update;
        let metric = if is_full_update {
            "SafeBrowsing.V5ProcessFullUpdate"
        } else {
            "SafeBrowsing.V5ProcessPartialUpdate"
        };

        let category = if self.is_first_update_after_v4_migration {
            if is_full_update {
                SafeBrowsingUpdateCategory::PostMigrationFullUpdate
            } else {
                SafeBrowsingUpdateCategory::PostMigrationPartialUpdate
            }
        } else if self.is_new_database {
            if is_full_update {
                SafeBrowsingUpdateCategory::NewDatabaseFullUpdate
            } else {
                SafeBrowsingUpdateCategory::NewDatabasePartialUpdate
            }
        } else if is_full_update {
            SafeBrowsingUpdateCategory::RegularFullUpdate
        } else {
            SafeBrowsingUpdateCategory::RegularPartialUpdate
        };
        record_update_category(category, &self.base.store_path);

        // Reset back to false even if the update fails later. Most cases are
        // expected to succeed, and cleaner metrics are preferred.
        self.is_first_update_after_v4_migration = false;
        self.is_new_database = false;

        let update_result = self.apply_update_internal(&v5_response, metric);

        let result_code = match &update_result {
            Ok(_) => V5ApplyUpdateResult::Success,
            Err(error) => *error,
        };

        // Record the state of the update to be shown in the Safe Browsing page.
        self.last_apply_update_result = result_code;

        record_apply_update_result(metric, result_code, &self.base.store_path);
        record_apply_update_duration(metric, timer.elapsed());

        update_result
    }

    /// `CollectStoreInfo`: the fields of `SBStore`, then the V5 fields.
    fn collect_store_info_v5(&self, store_info: &mut StoreInfo) {
        // The fields of `SBStore::CollectStoreInfo`.
        let suffix = get_uma_suffix_for_store(&self.base.store_path);
        // Strip the '.' at the front.
        store_info.file_name = Some(suffix.get(1..).unwrap_or_default().to_owned());
        store_info.file_size_bytes = Some(self.base.file_size);
        store_info.state = Some(String::from_utf8_lossy(self.get_store_state()).into_owned());
        let millis = if self.base.last_apply_update_time_millis.is_null() {
            0
        } else {
            (self.base.last_apply_update_time_millis - Time::UNIX_EPOCH).in_millis()
        };
        if millis != 0 {
            store_info.last_apply_update_time_millis = Some(millis as u64);
        }

        store_info.v5_update_status = Some(
            v5_apply_update_result_to_debugging_string(self.last_apply_update_result).to_owned(),
        );
        store_info.checks_attempted = Some(self.checks_attempted as u32);
        self.hash_prefix_list
            .get_prefix_info(&mut store_info.prefix_sets);
    }
}

impl SbStore for V5Store {
    fn base(&self) -> &SbStoreBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SbStoreBase {
        &mut self.base
    }

    /// `Reset()`.
    fn reset(&mut self) {
        self.expected_checksum.clear();
        self.hash_prefix_list.clear();
        self.version.clear();
        self.base.has_valid_data = false;
        self.base.file_size = 0;
    }

    /// `GetPathsInUse()`: the store file and the hash files in use.
    fn get_paths_in_use(&self) -> Vec<PathBuf> {
        let mut paths = vec![self.base.store_path.clone()];
        paths.extend(self.hash_prefix_list.get_paths());
        paths
    }

    /// `VerifyChecksum()`.
    fn verify_checksum(&mut self) -> bool {
        let timer = Instant::now();
        assert!(self.base.task_runner.runs_tasks_in_current_sequence());
        if !self.base.has_valid_data {
            // No need to verify the checksum: the store is already slated for
            // a full update.
            return true;
        }
        let checksum_matches = self.verify_checksum_internal();
        if !checksum_matches {
            self.last_apply_update_result = V5ApplyUpdateResult::ChecksumMismatchFailure;
        }
        record_apply_update_result(
            "SafeBrowsing.V5ReadFromDisk",
            if checksum_matches {
                V5ApplyUpdateResult::Success
            } else {
                V5ApplyUpdateResult::ChecksumMismatchFailure
            },
            &self.base.store_path,
        );
        let duration = micros_of(timer.elapsed());
        histograms().record(
            "SafeBrowsing.V5ReadFromDisk.VerifyChecksumDuration",
            duration,
        );
        histograms().record(
            "SafeBrowsing.SBReadFromDisk.VerifyChecksumDuration",
            duration,
        );
        checksum_matches
    }

    /// `CollectStoreInfo`: the fields of the store, with its V5 status.
    fn collect_store_info(&self, store_info: &mut StoreInfo) {
        self.collect_store_info_v5(store_info);
    }

    /// `GetMatchingHashPrefix(full_hash)`.
    ///
    /// # Panics
    ///
    /// Panics if the full hash is not 16 or 32 bytes, or is shorter than the
    /// prefix size, as the C++ `CHECK`s do.
    fn get_matching_hash_prefix(&mut self, full_hash: &[u8]) -> HashPrefixStr {
        assert!(full_hash.len() == 32 || full_hash.len() == 16);
        assert!(full_hash.len() >= self.prefix_size);
        self.checks_attempted += 1;
        self.hash_prefix_list.get_matching_hash_prefix(full_hash)
    }

    /// `ApplyUpdate(response, runner, callback)`: applies the update, and posts
    /// the new store, or nothing on failure, to `runner`.
    ///
    /// # Panics
    ///
    /// Panics if the response has no V5 response, as the C++ `CHECK` does.
    fn apply_update(
        &mut self,
        mut response: Box<SbUpdateResponse>,
        runner: Rc<dyn SequencedTaskRunner>,
        callback: UpdatedStoreReadyCallback,
    ) {
        let Some(v5_response) = response.v5_response.take() else {
            panic!("the update response has no V5 response");
        };
        let new_store = self
            .apply_update_to_new_store(v5_response)
            .ok()
            .map(|store| {
                SbStorePtr::new(
                    Box::new(store),
                    SbStoreDeleter::new(self.base.task_runner.clone()),
                )
            });
        // Posting the task is the last thing to do, as in the C++.
        runner.post_task(Box::new(move || callback(new_store)));
    }

    /// `GetStoreState()`: the version, which is the state of the V5 store.
    fn get_store_state(&self) -> &[u8] {
        &self.version
    }

    /// `GetMetricPrefix()`.
    fn get_metric_prefix(&self) -> String {
        "SafeBrowsing.V5Store".to_owned()
    }
}

/// `V5StoreFactory`: creates the V5 stores of the lists.
pub struct V5StoreFactory {
    /// The crypto calls of the stores.
    primitives: Rc<dyn Primitives>,
    /// The feature flags, which name the lists.
    features: FeatureList,
}

impl V5StoreFactory {
    /// Creates the factory with the crypto calls and the feature flags.
    pub fn new(primitives: Rc<dyn Primitives>, features: FeatureList) -> Self {
        Self {
            primitives,
            features,
        }
    }

    /// `CreateV5Store`: creates a store and reads its file from disk.
    pub fn create_v5_store(
        &self,
        task_runner: Rc<dyn SequencedTaskRunner>,
        store_path: &Path,
        prefix_size: PrefixSize,
        v4_store_path: &Path,
        is_eligible_for_v4_to_v5_disk_migration: bool,
        is_extensions_blocklist: bool,
    ) -> V5Store {
        let mut new_store = V5Store::new(
            task_runner,
            self.primitives.clone(),
            store_path,
            prefix_size,
            v4_store_path,
            is_eligible_for_v4_to_v5_disk_migration,
            is_extensions_blocklist,
        );
        new_store.initialize();
        new_store
    }
}

impl SbStoreFactory for V5StoreFactory {
    /// `CreateStore`.
    ///
    /// # Panics
    ///
    /// Panics if the list has no V5 prefix size, as the C++ `value()` does.
    fn create_store(
        &self,
        db_task_runner: Rc<dyn SequencedTaskRunner>,
        base_path: &Path,
        list_info: &ListInfo,
    ) -> SbStorePtr {
        let store_path = base_path.join(list_info.filename());
        let v4_store_path = base_path.join(list_info.v4_filename());
        let Some(prefix_size) = list_info.v5_prefix_size() else {
            panic!("the list has no V5 prefix size");
        };
        let is_eligible = *list_info.list_id() != get_url_csd_allowlist_id(&self.features);
        let is_extensions_blocklist =
            *list_info.list_id() == get_chrome_ext_malware_id(&self.features);
        let store = self.create_v5_store(
            db_task_runner.clone(),
            &store_path,
            prefix_size,
            &v4_store_path,
            is_eligible,
            is_extensions_blocklist,
        );
        SbStorePtr::new(Box::new(store), SbStoreDeleter::new(db_task_runner))
    }
}

#[cfg(test)]
mod tests;
