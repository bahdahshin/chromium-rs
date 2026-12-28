// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v4_store.h` and `.cc`.
//!
//! The store is a [`SbStore`] that keeps its hash prefixes in a [`HashPrefixMap`].
//! The crypto calls take a [`Primitives`] value that the caller supplies, as
//! `crypto::hash` is a trait here. The histograms go to the histogram sink of
//! the thread, see [`histograms`].

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::strings::base64_encode;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    Checksum, CompressionType,
    FetchThreatListUpdatesResponse_ListUpdateResponse_ResponseType as ResponseType,
    RiceDeltaEncoding, ThreatEntrySet,
};
use chromium_proto::components::safe_browsing::core::browser::db::v4_store::{
    HashFile, V4StoreFileFormat,
};
use chromium_proto::components::safe_browsing::core::common::proto::v5_store::V5StoreFileFormat;
use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_DatabaseInfo_StoreInfo as StoreInfo;
use chromium_proto::wire::Message;
use components_safe_browsing_s1::sb_store_file_format::SbStoreFileFormat;
use components_safe_browsing_s1::v4_rice::{V4DecodeResult, V4RiceDecoder};
use components_safe_browsing_s4::sb_protocol_manager_util::{
    get_chrome_ext_malware_id, get_uma_suffix_for_store, get_url_csd_allowlist_id, HashPrefixStr,
    ListInfo, ListUpdateResponse, PrefixSize, MAX_HASH_PREFIX_LENGTH, MIN_HASH_PREFIX_LENGTH,
};
use components_safe_browsing_s6::crx_id_util::generate_id_from_hash;
use components_safe_browsing_s6::hash_prefix_container::{
    get_path as get_hash_file_path, HashPrefixContainer, HashPrefixMapView, HashPrefixes,
};
use components_safe_browsing_s6::hash_prefix_map::{ApplyUpdateResult, HashPrefixMap};
use components_safe_browsing_s6::histograms::histograms;
use components_safe_browsing_s6::sb_store::{
    merge_update_loop, parse_and_validate_v4_store_file_format,
    parse_and_validate_v5_store_file_format, write_to_disk_loop, SafeBrowsingUpdateCategory,
    SbStore, SbStoreBase, SbStoreDeleter, SbStoreFactory, SbStorePtr, SbStoreUpdateResult,
    SbStoreWriteResult, SbUpdateResponse, StoreReadResult, UpdatedStoreReadyCallback,
    V5StoreReadResult, FILE_MAGIC, V4_FILE_VERSION,
};
use components_safe_browsing_s6::task_runner::SequencedTaskRunner;
use crypto_s1::hash::{HashKind, Hasher, SHA256_SIZE};
use crypto_s1::primitives::Primitives;

// UMA related strings.
// Part 1: Represent the overall operation being performed.
const PROCESS_FULL_UPDATE: &str = "SafeBrowsing.V4ProcessFullUpdate";
const PROCESS_PARTIAL_UPDATE: &str = "SafeBrowsing.V4ProcessPartialUpdate";
const READ_FROM_DISK: &str = "SafeBrowsing.V4ReadFromDisk";
/// The histogram prefix of the checksum duration that the SB store also records.
const SB_READ_FROM_DISK: &str = "SafeBrowsing.SBReadFromDisk";
// Part 2: Represent the sub-operation being performed as part of the larger
// operation from part 1.
const APPLY_UPDATE: &str = ".ApplyUpdate";
const DECODE_ADDITIONS: &str = ".DecodeAdditions";
const DECODE_REMOVALS: &str = ".DecodeRemovals";
const ADDITIONS_HASHES_COUNT_PARTIAL_UPDATE: &str = ".AdditionsHashesCount";
const ADDITIONS_HASHES_COUNT_FULL_UPDATE: &str = ".AdditionsHashesCount2";
const REMOVALS_HASHES_COUNT: &str = ".RemovalsHashesCount";
const APPLY_UPDATE_DURATION: &str = ".ApplyUpdateDuration";
const VERIFY_CHECKSUM_DURATION: &str = ".VerifyChecksumDuration";
// Part 3: Represent the unit of value being measured and logged.
const RESULT: &str = ".Result";

/// `kV4ExtensionIdPrefixSize`: the prefix size of the extension IDs.
const V4_EXTENSION_ID_PREFIX_SIZE: PrefixSize = 32;

/// Enumerate different failure events while writing the file to disk after
/// applying updates for histogramming purposes. Do not change the ordering of
/// these values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum StoreWriteResult {
    /// No errors.
    WriteSuccess = 0,
    /// Reserved for errors in parsing this enum.
    UnexpectedWriteFailure = 1,
    /// The proto being written to disk was not a FULL_UPDATE proto.
    InvalidResponseTypeFailure = 2,
    /// Number of bytes written to disk was different from the size of the proto.
    UnexpectedBytesWrittenFailure = 3,
    /// Renaming the temporary file to the store file failed.
    UnableToRenameFailure = 4,
}

/// Enumerate different results of the migration attempt from v5 to v4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum V5ToV4MigrationResult {
    /// The disk is already in v4 format (migration not needed).
    DiskAlreadyV4 = 0,
    /// The migration from v5 to v4 completed successfully.
    V5ToV4MigrationSucceeded = 1,
    /// The v5 store file was not found on disk.
    V5StoreNotFound = 2,
    /// Failed to read or validate the v5 store file from disk.
    ReadV5Failed = 3,
    /// The prefix size in v5 hash file doesn't match the expected V4 prefix size.
    PrefixSizeMismatchFailure = 4,
    /// The referenced v5 hash file is missing from disk.
    HashFileMissingFailure = 5,
    /// Failed to rename/move the v5 hash file to the v4 path.
    RenameHashFileFailure = 6,
    /// Failed to write the new V4StoreFileFormat proto to disk.
    WriteV4FileFailure = 7,
    /// Failed to rename the temp V4 store file to the final path.
    RenameV4StoreFileFailure = 8,
    /// Failed to serialize the new V4StoreFileFormat proto.
    ProtoSerializationFailure = 9,
    /// V5 to V4 migration was ineligible, and wiping V5 failed.
    StoreIneligibleWipeFailed = 10,
    /// V5 to V4 migration was ineligible, and wiping V5 succeeded.
    StoreIneligibleWipeSucceeded = 11,
    /// Failed to migrate extensions blocklist due to conversion or write failure.
    ExtensionBlocklistMigrationFailed = 12,
}

/// Enumerate different results of converting the extensions blocklist from v5 to
/// v4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConvertExtensionBlocklistV5ToV4Result {
    /// Conversion succeeded.
    Success = 0,
    /// Failed to read the v5 hash file.
    ReadV5Failed = 1,
    /// The v5 hash file size is not a multiple of the expected hash size.
    InvalidFileSize = 2,
    /// Failed to write the converted v4 hash file.
    WriteV4Failed = 3,
    /// The V5 store's checksum did not match the V5 data on disk.
    V5ChecksumMismatch = 4,
}

/// The values of the `ApplyUpdateType` of the update histogram. They are
/// persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum ApplyUpdateType {
    Invalid = 0,
    Full = 1,
    Partial = 2,
}

/// Stores the iterator to the last element merged from the hash prefix map for a
/// given prefix size. The C++ iterator is the offset of the next element in the
/// list of hash prefixes of that size.
///
/// For instance: `{4: 3 * 4, 5: 1 * 5}` means that three hash prefixes of
/// length 4, and one hash prefix of length 5, have been merged already.
pub type IteratorMap = HashMap<PrefixSize, usize>;

// Histogram helpers. Each records the value under the name and under the name
// with the suffix of the store, as the C++ helpers do.

fn record_with_suffix(metric: &str, value: i64, suffix: &str) {
    histograms().record(metric, value);
    histograms().record(&format!("{metric}{suffix}"), value);
}

fn record_enum_with_and_without_suffix(metric: &str, value: i64, file_path: &Path) {
    let suffix = get_uma_suffix_for_store(file_path);
    record_with_suffix(&format!("{metric}{RESULT}"), value, &suffix);
}

fn record_count_with_and_without_suffix(metric: &str, value: i64, file_path: &Path) {
    let suffix = get_uma_suffix_for_store(file_path);
    record_with_suffix(metric, value, &suffix);
}

fn record_apply_update_result(base_metric: &str, result: ApplyUpdateResult, file_path: &Path) {
    record_enum_with_and_without_suffix(
        &format!("{base_metric}{APPLY_UPDATE}"),
        result as i64,
        file_path,
    );
}

fn record_update_category(category: SafeBrowsingUpdateCategory, file_path: &Path) {
    let suffix = get_uma_suffix_for_store(file_path);
    let value = category as i64;
    histograms().record("SafeBrowsing.V4Update.Category", value);
    histograms().record(&format!("SafeBrowsing.V4Update.Category{suffix}"), value);
    histograms().record("SafeBrowsing.SBUpdate.Category", value);
    histograms().record(&format!("SafeBrowsing.SBUpdate.Category{suffix}"), value);
}

fn record_additions_hashes_count(base_metric: &str, count: i64, file_path: &Path) {
    if base_metric == PROCESS_FULL_UPDATE {
        record_count_with_and_without_suffix(
            &format!("{base_metric}{ADDITIONS_HASHES_COUNT_FULL_UPDATE}"),
            count,
            file_path,
        );
    } else {
        record_count_with_and_without_suffix(
            &format!("{base_metric}{ADDITIONS_HASHES_COUNT_PARTIAL_UPDATE}"),
            count,
            file_path,
        );
    }
}

fn record_removals_hashes_count(base_metric: &str, count: i64, file_path: &Path) {
    record_count_with_and_without_suffix(
        &format!("{base_metric}{REMOVALS_HASHES_COUNT}"),
        count,
        file_path,
    );
}

fn record_apply_update_duration(base_metric: &str, duration: std::time::Duration) {
    histograms().record(
        &format!("{base_metric}{APPLY_UPDATE_DURATION}"),
        duration.as_millis() as i64,
    );
}

fn record_verify_checksum_duration(base_metric: &str, duration: std::time::Duration) {
    histograms().record(
        &format!("{base_metric}{VERIFY_CHECKSUM_DURATION}"),
        duration.as_millis() as i64,
    );
}

fn record_store_read_result(result: StoreReadResult) {
    histograms().record("SafeBrowsing.V4StoreRead.Result", result as i64);
    histograms().record(
        "SafeBrowsing.SBStoreRead.Success",
        i64::from(result == StoreReadResult::ReadSuccess),
    );
}

fn record_store_write_result(result: StoreWriteResult) {
    histograms().record("SafeBrowsing.V4StoreWrite.Result", result as i64);
}

fn record_migration_time(elapsed: std::time::Duration, store_path: &Path) {
    let suffix = get_uma_suffix_for_store(store_path);
    if !suffix.is_empty() {
        histograms().record(
            &format!("SafeBrowsing.V4Store.V5ToV4Migration.TimeTaken{suffix}"),
            elapsed.as_millis() as i64,
        );
    }
}

/// `base::Time::Now()`: the wall clock. The time is the microseconds since the
/// Unix epoch, as the `Time` of `chromium-base` counts them.
fn time_now() -> Time {
    let micros = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since_epoch| since_epoch.as_micros() as i64)
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `base::FilePath::InsertBeforeExtension`: inserts `suffix` before the
/// extension of the file name.
fn insert_before_extension(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_os_string();
    name.push(suffix);
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    path.with_file_name(name)
}

/// `base::FilePath::AddExtensionASCII`: appends `.extension` to the file name.
fn add_extension(path: &Path, extension: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(extension);
    PathBuf::from(name)
}

/// `base::DeleteFile` without recursion: deletes the file, or an empty
/// directory. A path that does not exist counts as deleted. A directory that is
/// not empty is not deleted.
fn delete_file(path: &Path) -> bool {
    let result = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => true,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// A view of the hash prefix map `map`, as `HashPrefixMapView`.
fn view_of(map: &BTreeMap<PrefixSize, HashPrefixes>) -> HashPrefixMapView<'_> {
    map.iter()
        .map(|(size, prefixes)| (*size, prefixes.as_slice()))
        .collect()
}

/// Converts the `ApplyUpdateResult` of a merge loop.
fn apply_result_of(result: SbStoreUpdateResult) -> ApplyUpdateResult {
    match result {
        SbStoreUpdateResult::Success => ApplyUpdateResult::ApplyUpdateSuccess,
        SbStoreUpdateResult::AdditionsHasExistingPrefixFailure => {
            ApplyUpdateResult::AdditionsHasExistingPrefixFailure
        }
        SbStoreUpdateResult::RemovalsIndexTooLargeFailure => {
            ApplyUpdateResult::RemovalsIndexTooLargeFailure
        }
        SbStoreUpdateResult::ChecksumMismatchFailure => ApplyUpdateResult::ChecksumMismatchFailure,
    }
}

/// Factory for creating V4Store instances. It implements [`SbStoreFactory`].
/// Tests can supply another `Primitives` for the crypto calls.
pub struct V4StoreFactory {
    primitives: Rc<dyn Primitives>,
    features: FeatureList,
}

impl V4StoreFactory {
    /// Creates the factory. `features` gives the list identifiers.
    pub fn new(primitives: Rc<dyn Primitives>, features: FeatureList) -> Self {
        Self {
            primitives,
            features,
        }
    }

    /// `CreateV4Store`: creates a store and reads it from disk.
    ///
    /// `store_path` is the location of the store, `v5_prefix_size` is the prefix
    /// size of the corresponding V5 store, if a migration is planned.
    ///
    /// # Panics
    ///
    /// Panics if `v5_prefix_size` is zero, or if `is_extensions_blocklist` is set
    /// with a size other than 16 (the C++ `CHECK`s).
    pub fn create_v4_store(
        &self,
        task_runner: Rc<dyn SequencedTaskRunner>,
        store_path: &Path,
        v5_prefix_size: PrefixSize,
        is_eligible_for_migration: bool,
        is_extensions_blocklist: bool,
    ) -> SbStorePtr {
        let mut store = V4Store::new(
            self.primitives.clone(),
            task_runner.clone(),
            store_path,
            v5_prefix_size,
            is_eligible_for_migration,
            is_extensions_blocklist,
            0,
        );
        store.initialize();
        SbStorePtr::new(Box::new(store), SbStoreDeleter::new(task_runner))
    }
}

impl SbStoreFactory for V4StoreFactory {
    /// `CreateStore`: the store of `list_info` in `base_path`.
    ///
    /// # Panics
    ///
    /// Panics if the list has no V5 prefix size (the C++ `value()` of the
    /// optional), or as [`V4StoreFactory::create_v4_store`] does.
    fn create_store(
        &self,
        db_task_runner: Rc<dyn SequencedTaskRunner>,
        base_path: &Path,
        list_info: &ListInfo,
    ) -> SbStorePtr {
        let store_path = base_path.join(list_info.filename());
        let v5_prefix_size = list_info
            .v5_prefix_size()
            .expect("the list has a V5 prefix size");
        let is_eligible_for_migration =
            list_info.list_id() != &get_url_csd_allowlist_id(&self.features);
        let is_extensions_blocklist =
            list_info.list_id() == &get_chrome_ext_malware_id(&self.features);
        self.create_v4_store(
            db_task_runner,
            &store_path,
            v5_prefix_size,
            is_eligible_for_migration,
            is_extensions_blocklist,
        )
    }
}

/// The V4 store: the hash prefixes of one list, in a file and in memory.
pub struct V4Store {
    base: SbStoreBase,
    primitives: Rc<dyn Primitives>,
    /// The hash prefixes, by prefix size. C++ `hash_prefix_map_`.
    hash_prefix_map: Box<HashPrefixMap>,
    /// Records the status of the update being applied to the database. `None`
    /// is C++ `APPLY_UPDATE_RESULT_MAX`, which is not set yet.
    last_apply_update_result: Option<ApplyUpdateResult>,
    /// The checksum value as read from the disk, until it is verified. Once
    /// verified, it is cleared.
    expected_checksum: Vec<u8>,
    /// Records the number of times the store was looked up.
    checks_attempted: usize,
    /// The expected prefix size for the hash prefixes in the V5 store.
    v5_prefix_size: PrefixSize,
    /// Whether this store is eligible for V5 to V4 disk migration.
    is_eligible_for_migration: bool,
    /// Whether this store is for the extensions blocklist.
    is_extensions_blocklist: bool,
    /// The state of the store, as text. It is `state_bytes` read as UTF-8, with
    /// invalid bytes replaced, for the `&str` accessors.
    state: String,
    /// The state of the store, as the server returned it in the last applied
    /// update response. C++ `state_`: the exact bytes, which are written to the
    /// file and sent back as they are.
    state_bytes: Vec<u8>,
    /// True if the store was migrated from V5 and no update has been applied yet
    /// since migration.
    is_first_update_after_v5_migration: bool,
    /// True if the database is new and no update has been applied yet.
    is_new_database: bool,
}

impl V4Store {
    /// The constructor. It does not read the store file from disk.
    ///
    /// `old_file_size` is the size of the existing file on disk for this store,
    /// or 0. It is needed to report the file size even if writing the new file
    /// fails after an update was applied.
    ///
    /// # Panics
    ///
    /// Panics if `v5_prefix_size` is zero, or if `is_extensions_blocklist` is set
    /// with a size other than 16 (the C++ `CHECK`s).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        primitives: Rc<dyn Primitives>,
        task_runner: Rc<dyn SequencedTaskRunner>,
        store_path: &Path,
        v5_prefix_size: PrefixSize,
        is_eligible_for_migration: bool,
        is_extensions_blocklist: bool,
        old_file_size: i64,
    ) -> Self {
        assert!(v5_prefix_size > 0, "the V5 prefix size is zero");
        if is_extensions_blocklist {
            assert_eq!(
                v5_prefix_size, 16,
                "the extensions blocklist has 16-byte hashes"
            );
        }
        let hash_prefix_map = Box::new(HashPrefixMap::new(
            store_path,
            Some(task_runner.clone()),
            components_safe_browsing_s6::hash_prefix_container::DEFAULT_BUFFER_SIZE,
        ));
        Self {
            base: SbStoreBase::new(task_runner, store_path, old_file_size),
            primitives,
            hash_prefix_map,
            last_apply_update_result: None,
            expected_checksum: Vec::new(),
            checks_attempted: 0,
            v5_prefix_size,
            is_eligible_for_migration,
            is_extensions_blocklist,
            state: String::new(),
            state_bytes: Vec::new(),
            is_first_update_after_v5_migration: false,
            is_new_database: false,
        }
    }

    /// Sets the state to the exact bytes of the server, and its text.
    fn set_state(&mut self, state: &[u8]) {
        self.state_bytes = state.to_vec();
        self.state = String::from_utf8_lossy(state).into_owned();
    }

    /// `state()`: the state of the store, as the server returned it.
    pub fn state(&self) -> &str {
        &self.state
    }

    /// `Initialize()`: reads the store file from disk and populates the in-memory
    /// representation of the hash prefixes.
    ///
    /// # Panics
    ///
    /// Panics if the store already has a state (the C++ `DCHECK`).
    pub fn initialize(&mut self) {
        debug_assert!(
            self.state_bytes.is_empty(),
            "the store was already initialized"
        );
        let store_read_result = self.read_from_disk();
        self.base.has_valid_data = store_read_result == StoreReadResult::ReadSuccess;
        record_store_read_result(store_read_result);
    }

    /// `DebugString()`: the path and the state of the store.
    pub fn debug_string(&self) -> String {
        format!(
            "path: {}; state: {}",
            self.base.store_path.display(),
            base64_encode(&self.state_bytes)
        )
    }

    /// `ProcessFullUpdate`: processes a FULL_UPDATE response and updates the
    /// store. The checksum check is delayed when `delay_checksum_check` is set.
    fn process_full_update(
        &mut self,
        metric: &str,
        response: &ListUpdateResponse,
        delay_checksum_check: bool,
    ) -> ApplyUpdateResult {
        debug_assert!(response.has_response_type());
        debug_assert_eq!(response.response_type(), ResponseType::FULL_UPDATE);
        // The full update is processed in lexicographical order for the checksum,
        // as in C++.
        self.process_update(metric, &BTreeMap::new(), response, delay_checksum_check)
    }

    /// `ProcessFullUpdateAndWriteToDisk`: processes a FULL_UPDATE response, and
    /// writes the merged store to disk.
    pub fn process_full_update_and_write_to_disk(
        &mut self,
        metric: &str,
        response: Box<ListUpdateResponse>,
    ) -> ApplyUpdateResult {
        let result = self.process_full_update(metric, &response, false);
        if result == ApplyUpdateResult::ApplyUpdateSuccess {
            let checksum = response.checksum();
            let checksum = checksum.clone();
            drop(response);
            record_store_write_result(self.write_to_disk_checksum(checksum));
            return self.hash_prefix_map.is_valid();
        }
        result
    }

    /// `ProcessPartialUpdateAndWriteToDisk`: merges the hash prefixes of
    /// `hash_prefix_map_old` and `response`, and writes the merged store to disk.
    pub fn process_partial_update_and_write_to_disk(
        &mut self,
        metric: &str,
        hash_prefix_map_old: &HashPrefixMapView<'_>,
        response: Box<ListUpdateResponse>,
    ) -> ApplyUpdateResult {
        debug_assert!(response.has_response_type());
        debug_assert_eq!(response.response_type(), ResponseType::PARTIAL_UPDATE);
        let result = self.process_update(metric, hash_prefix_map_old, &response, false);
        if result == ApplyUpdateResult::ApplyUpdateSuccess {
            let checksum = response.checksum().clone();
            drop(response);
            record_store_write_result(self.write_to_disk_checksum(checksum));
            return self.hash_prefix_map.is_valid();
        }
        result
    }

    /// `ProcessUpdate`: the removals and the additions of `response` are applied
    /// to `hash_prefix_map_old`, and the result is the store.
    fn process_update(
        &mut self,
        metric: &str,
        hash_prefix_map_old: &HashPrefixMapView<'_>,
        response: &ListUpdateResponse,
        delay_checksum_check: bool,
    ) -> ApplyUpdateResult {
        let mut raw_removals: Option<Vec<i32>> = None;
        let removals_size = response.removals.len();
        debug_assert!(removals_size <= 1);
        if removals_size == 1 {
            let removal: &ThreatEntrySet = &response.removals[0];
            let compression_type = removal.compression_type();
            if compression_type == CompressionType::RAW {
                raw_removals = Some(removal.raw_indices().indices.clone());
            } else if compression_type == CompressionType::RICE {
                let rice_indices: RiceDeltaEncoding =
                    removal.rice_indices.clone().unwrap_or_default();
                let mut rice_removals = Vec::new();
                let decode_result = V4RiceDecoder::decode_integers(
                    rice_indices.first_value(),
                    rice_indices.rice_parameter(),
                    rice_indices.num_entries(),
                    rice_indices.encoded_data(),
                    &mut rice_removals,
                );
                record_decode_removals_result(metric, decode_result, &self.base.store_path);
                if decode_result != V4DecodeResult::Success {
                    return ApplyUpdateResult::RiceDecodingFailure;
                }
                raw_removals = Some(rice_removals);
            } else {
                return ApplyUpdateResult::UnexpectedCompressionTypeRemovalsFailure;
            }
        }
        if let Some(removals) = &raw_removals {
            record_removals_hashes_count(metric, removals.len() as i64, &self.base.store_path);
        }

        let mut hash_prefix_map: BTreeMap<PrefixSize, HashPrefixes> = BTreeMap::new();
        let apply_update_result = self.update_hash_prefix_map_from_additions(
            metric,
            &response.additions,
            &mut hash_prefix_map,
        );
        if apply_update_result != ApplyUpdateResult::ApplyUpdateSuccess {
            return apply_update_result;
        }

        let expected_checksum = if response.has_checksum() && response.checksum().has_sha256() {
            response.checksum().sha256().to_vec()
        } else {
            Vec::new()
        };

        if delay_checksum_check {
            debug_assert!(hash_prefix_map_old.is_empty());
            debug_assert!(raw_removals.is_none());
            // The checksum check is delayed at startup, to load the database
            // quickly. The old map is empty, so the new map is copied over.
            for (size, prefixes) in &hash_prefix_map {
                self.hash_prefix_map.append(*size, prefixes);
            }
            // The checksum is calculated later, and if it does not match, the
            // store is reset.
            self.expected_checksum = expected_checksum;
        } else {
            let view = view_of(&hash_prefix_map);
            let apply_update_result = self.merge_update(
                hash_prefix_map_old,
                &view,
                raw_removals.as_deref(),
                &expected_checksum,
            );
            if apply_update_result != ApplyUpdateResult::ApplyUpdateSuccess {
                return apply_update_result;
            }
        }

        self.set_state(response.new_client_state());
        ApplyUpdateResult::ApplyUpdateSuccess
    }

    /// `UpdateHashPrefixMapFromAdditions`: adds the hash prefixes of `additions`
    /// to `additions_map`. The additions are decoded when they are Rice-encoded.
    fn update_hash_prefix_map_from_additions(
        &self,
        metric: &str,
        additions: &[ThreatEntrySet],
        additions_map: &mut BTreeMap<PrefixSize, HashPrefixes>,
    ) -> ApplyUpdateResult {
        for addition in additions {
            let apply_update_result: ApplyUpdateResult;
            let compression_type = addition.compression_type();
            if compression_type == CompressionType::RAW {
                let raw_hashes = addition.raw_hashes();
                // A negative prefix size wraps around, as in C++, and is then too
                // large.
                apply_update_result = Self::add_unlumped_hashes(
                    raw_hashes.prefix_size() as PrefixSize,
                    raw_hashes.raw_hashes(),
                    additions_map,
                );
            } else if compression_type == CompressionType::RICE {
                let rice_hashes: RiceDeltaEncoding =
                    addition.rice_hashes.clone().unwrap_or_default();
                let mut raw_hashes: Vec<u32> = Vec::new();
                let decode_result = V4RiceDecoder::decode_prefixes(
                    rice_hashes.first_value(),
                    rice_hashes.rice_parameter(),
                    rice_hashes.num_entries(),
                    rice_hashes.encoded_data(),
                    &mut raw_hashes,
                );
                record_decode_additions_result(metric, decode_result, &self.base.store_path);
                if decode_result != V4DecodeResult::Success {
                    return ApplyUpdateResult::RiceDecodingFailure;
                }
                // The C++ code takes the bytes of the 32-bit numbers in native
                // order.
                let raw_bytes: Vec<u8> = raw_hashes
                    .iter()
                    .flat_map(|hash| hash.to_ne_bytes())
                    .collect();
                record_additions_hashes_count(
                    metric,
                    raw_bytes.len() as i64,
                    &self.base.store_path,
                );
                // Rice-Golomb encoding is used to send compressed 4-byte hash
                // prefixes. Longer prefixes are not compressed, and are sent raw.
                const RICE_PREFIX_SIZE: PrefixSize = 4;
                apply_update_result =
                    Self::add_unlumped_hashes(RICE_PREFIX_SIZE, &raw_bytes, additions_map);
            } else {
                return ApplyUpdateResult::UnexpectedCompressionTypeAdditionsFailure;
            }

            if apply_update_result != ApplyUpdateResult::ApplyUpdateSuccess {
                // An error discards the whole update.
                return apply_update_result;
            }
        }
        ApplyUpdateResult::ApplyUpdateSuccess
    }

    /// `AddUnlumpedHashes`: if `prefix_size` is in range, and the length of
    /// `raw_hashes` is a multiple of it, appends the bytes to the entry of that
    /// size in `additions_map`.
    pub fn add_unlumped_hashes(
        prefix_size: PrefixSize,
        raw_hashes: &[u8],
        additions_map: &mut BTreeMap<PrefixSize, HashPrefixes>,
    ) -> ApplyUpdateResult {
        if prefix_size < MIN_HASH_PREFIX_LENGTH {
            return ApplyUpdateResult::PrefixSizeTooSmallFailure;
        }
        if prefix_size > MAX_HASH_PREFIX_LENGTH {
            return ApplyUpdateResult::PrefixSizeTooLargeFailure;
        }
        if !raw_hashes.len().is_multiple_of(prefix_size) {
            return ApplyUpdateResult::AdditionsSizeUnexpectedFailure;
        }
        additions_map
            .entry(prefix_size)
            .or_default()
            .extend_from_slice(raw_hashes);
        ApplyUpdateResult::ApplyUpdateSuccess
    }

    /// `GetNextSmallestUnmergedPrefix`: the smallest hash prefix that is not
    /// merged yet, in dictionary order. `iterator_map` gives how many prefixes of
    /// each size are merged. Returns whether there is one.
    pub fn get_next_smallest_unmerged_prefix(
        hash_prefix_map: &HashPrefixMapView<'_>,
        iterator_map: &IteratorMap,
        smallest_hash_prefix: &mut HashPrefixStr,
    ) -> bool {
        let mut has_unmerged = false;
        for (&prefix_size, &start) in iterator_map {
            let Some(hash_prefixes) = hash_prefix_map.get(&prefix_size) else {
                panic!("the iterator map has a size that the map does not have");
            };
            let distance = hash_prefixes.len() - start.min(hash_prefixes.len());
            assert_eq!(
                0,
                distance % prefix_size,
                "the prefixes have the prefix size"
            );
            if prefix_size <= distance {
                let current = &hash_prefixes[start..start + prefix_size];
                if !has_unmerged || smallest_hash_prefix.as_slice() > current {
                    has_unmerged = true;
                    smallest_hash_prefix.clear();
                    smallest_hash_prefix.extend_from_slice(current);
                }
            }
        }
        has_unmerged
    }

    /// `InitializeIteratorMap`: sets the iterator of each size to the start of
    /// its list.
    pub fn initialize_iterator_map(
        hash_prefix_map: &HashPrefixMapView<'_>,
        iterator_map: &mut IteratorMap,
    ) {
        for &size in hash_prefix_map.keys() {
            iterator_map.insert(size, 0);
        }
    }

    /// `MergeUpdateFast`: the merge when both maps have exactly one prefix size.
    fn merge_update_fast(
        &mut self,
        old_prefixes_map: &HashPrefixMapView<'_>,
        additions_map: &HashPrefixMapView<'_>,
        raw_removals: Option<&[i32]>,
        expected_checksum: &[u8],
    ) -> ApplyUpdateResult {
        let (&prefix_size, &old_prefixes) = old_prefixes_map
            .iter()
            .next()
            .expect("the old map has one size");
        let (_, &additions) = additions_map
            .iter()
            .next()
            .expect("the additions map has one size");
        let primitives = self.primitives.clone();
        let result = merge_update_loop(
            primitives.as_ref(),
            prefix_size,
            old_prefixes,
            additions,
            raw_removals,
            expected_checksum,
            self.hash_prefix_map.as_mut(),
        );
        apply_result_of(result)
    }

    /// `MergeUpdate`: merges the hash prefixes of `old_prefixes_map` and
    /// `additions_map` into the store, without the entries that `raw_removals`
    /// names. The checksum of the result must match `expected_checksum`, if it is
    /// not empty.
    fn merge_update(
        &mut self,
        old_prefixes_map: &HashPrefixMapView<'_>,
        additions_map: &HashPrefixMapView<'_>,
        raw_removals: Option<&[i32]>,
        expected_checksum: &[u8],
    ) -> ApplyUpdateResult {
        debug_assert!(self.hash_prefix_map.view().is_empty());

        if let Some(removals) = raw_removals {
            if removals.iter().any(|&index| index < 0) {
                return ApplyUpdateResult::RemovalsIndexNegativeFailure;
            }
        }

        let calculate_checksum = !expected_checksum.is_empty();
        if calculate_checksum && expected_checksum.len() != SHA256_SIZE {
            return ApplyUpdateResult::ChecksumMismatchFailure;
        }

        self.hash_prefix_map.clear();

        if old_prefixes_map.len() == 1
            && additions_map.len() == 1
            && old_prefixes_map.keys().next() == additions_map.keys().next()
        {
            return self.merge_update_fast(
                old_prefixes_map,
                additions_map,
                raw_removals,
                expected_checksum,
            );
        }

        let mut old_iterator_map = IteratorMap::new();
        let mut next_smallest_prefix_old = HashPrefixStr::new();
        Self::initialize_iterator_map(old_prefixes_map, &mut old_iterator_map);
        let mut old_has_unmerged = Self::get_next_smallest_unmerged_prefix(
            old_prefixes_map,
            &old_iterator_map,
            &mut next_smallest_prefix_old,
        );

        let mut additions_iterator_map = IteratorMap::new();
        let mut next_smallest_prefix_additions = HashPrefixStr::new();
        Self::initialize_iterator_map(additions_map, &mut additions_iterator_map);
        let mut additions_has_unmerged = Self::get_next_smallest_unmerged_prefix(
            additions_map,
            &additions_iterator_map,
            &mut next_smallest_prefix_additions,
        );

        // Classical merge sort. The two maps are merged, and at least one of them
        // still has elements to merge.
        let primitives = self.primitives.clone();
        let mut checksum_ctx = Hasher::new(primitives.as_ref(), HashKind::Sha256);

        // The number of elements picked from the old map. It decides which
        // elements are dropped by the removals. Picked is not merged: a picked
        // element is not merged if its index is in the removals.
        let mut total_picked_from_old: i64 = 0;
        let mut removals_pos: usize = 0;
        while old_has_unmerged || additions_has_unmerged {
            // The same prefix in the store and in the additions means that the
            // update is wrong.
            if old_has_unmerged
                && additions_has_unmerged
                && next_smallest_prefix_old == next_smallest_prefix_additions
            {
                return ApplyUpdateResult::AdditionsHasExistingPrefixFailure;
            }

            // Pick the next hash prefix from the map that keeps the result sorted.
            let pick_from_old = old_has_unmerged
                && (!additions_has_unmerged
                    || next_smallest_prefix_old < next_smallest_prefix_additions);

            if pick_from_old {
                let size = next_smallest_prefix_old.len();
                // One prefix of this size is merged from the old store.
                if let Some(offset) = old_iterator_map.get_mut(&size) {
                    *offset += size;
                }

                let is_removed = raw_removals.is_some_and(|removals| {
                    removals_pos < removals.len()
                        && i64::from(removals[removals_pos]) == total_picked_from_old
                });
                if !is_removed {
                    self.hash_prefix_map.append(size, &next_smallest_prefix_old);
                    if calculate_checksum {
                        checksum_ctx.update(&next_smallest_prefix_old);
                    }
                } else {
                    // The element is not added to the new map. The removals move on.
                    removals_pos += 1;
                }

                total_picked_from_old += 1;

                old_has_unmerged = Self::get_next_smallest_unmerged_prefix(
                    old_prefixes_map,
                    &old_iterator_map,
                    &mut next_smallest_prefix_old,
                );
            } else {
                let size = next_smallest_prefix_additions.len();
                self.hash_prefix_map
                    .append(size, &next_smallest_prefix_additions);
                if calculate_checksum {
                    checksum_ctx.update(&next_smallest_prefix_additions);
                }
                // One prefix of this size is merged from the update.
                if let Some(offset) = additions_iterator_map.get_mut(&size) {
                    *offset += size;
                }
                additions_has_unmerged = Self::get_next_smallest_unmerged_prefix(
                    additions_map,
                    &additions_iterator_map,
                    &mut next_smallest_prefix_additions,
                );
            }
        }

        if let Some(removals) = raw_removals {
            if removals_pos != removals.len() {
                return ApplyUpdateResult::RemovalsIndexTooLargeFailure;
            }
        }

        if calculate_checksum {
            let mut checksum = [0u8; SHA256_SIZE];
            checksum_ctx.finish(&mut checksum);
            if expected_checksum != checksum.as_slice() {
                return ApplyUpdateResult::ChecksumMismatchFailure;
            }
        }

        ApplyUpdateResult::ApplyUpdateSuccess
    }

    /// `AttemptV5ToV4Migration`: migrates the V5 store if it is there and the V4
    /// store is not.
    fn attempt_v5_to_v4_migration(&mut self) -> V5ToV4MigrationResult {
        if self.base.store_path.exists() {
            return V5ToV4MigrationResult::DiskAlreadyV4;
        }
        let v5_store_path = insert_before_extension(&self.base.store_path, "_v5");
        if !v5_store_path.exists() {
            return V5ToV4MigrationResult::V5StoreNotFound;
        }

        let timer = Instant::now();
        let result = if !self.is_eligible_for_migration {
            if self.wipe_v5_store(&v5_store_path) {
                V5ToV4MigrationResult::StoreIneligibleWipeSucceeded
            } else {
                V5ToV4MigrationResult::StoreIneligibleWipeFailed
            }
        } else {
            self.migrate_from_v5(&v5_store_path)
        };
        record_migration_time(timer.elapsed(), &self.base.store_path);
        result
    }

    /// `ReadFromDisk`: migrates from V5 if needed, and reads the store file.
    pub fn read_from_disk(&mut self) -> StoreReadResult {
        let migration_result = self.attempt_v5_to_v4_migration();
        histograms().record(
            "SafeBrowsing.V4Store.V5ToV4MigrationResult",
            migration_result as i64,
        );
        if migration_result == V5ToV4MigrationResult::V5StoreNotFound {
            self.is_new_database = true;
        } else if migration_result != V5ToV4MigrationResult::DiskAlreadyV4 {
            self.is_first_update_after_v5_migration = true;
        }

        match migration_result {
            V5ToV4MigrationResult::DiskAlreadyV4
            | V5ToV4MigrationResult::V5ToV4MigrationSucceeded => self.read_from_disk_internal(),
            V5ToV4MigrationResult::StoreIneligibleWipeSucceeded => {
                StoreReadResult::V5ToV4MigrationWipedSuccessfully
            }
            V5ToV4MigrationResult::V5StoreNotFound => StoreReadResult::FileUnreadableFailure,
            V5ToV4MigrationResult::ReadV5Failed
            | V5ToV4MigrationResult::PrefixSizeMismatchFailure
            | V5ToV4MigrationResult::HashFileMissingFailure
            | V5ToV4MigrationResult::RenameHashFileFailure
            | V5ToV4MigrationResult::WriteV4FileFailure
            | V5ToV4MigrationResult::RenameV4StoreFileFailure
            | V5ToV4MigrationResult::ProtoSerializationFailure
            | V5ToV4MigrationResult::StoreIneligibleWipeFailed
            | V5ToV4MigrationResult::ExtensionBlocklistMigrationFailed => {
                StoreReadResult::V5ToV4MigrationFailure
            }
        }
    }

    /// `ReadFromDiskInternal`: reads the V4 store file directly.
    fn read_from_disk_internal(&mut self) -> StoreReadResult {
        let mut file_format = V4StoreFileFormat::default();
        let mut file_size: i64 = 0;
        let validation_result = parse_and_validate_v4_store_file_format(
            &self.base.store_path,
            &mut file_format,
            Some(&mut file_size),
        );
        if validation_result != StoreReadResult::ReadSuccess {
            return validation_result;
        }

        let mut apply_update_result = self
            .hash_prefix_map
            .read_from_disk(&SbStoreFileFormat::from_v4(&mut file_format));
        if apply_update_result == ApplyUpdateResult::ApplyUpdateSuccess {
            let response = file_format.list_update_response.take().unwrap_or_default();
            apply_update_result = self.process_full_update_for_read(&response);
        }

        record_apply_update_result(READ_FROM_DISK, apply_update_result, &self.base.store_path);
        self.last_apply_update_result = Some(apply_update_result);
        if apply_update_result != ApplyUpdateResult::ApplyUpdateSuccess {
            self.hash_prefix_map.clear();
            return StoreReadResult::HashPrefixMapGenerationFailure;
        }

        // The file was parsed correctly, so its size is known.
        self.base.file_size = file_size;
        for hash_file in &file_format.hash_files {
            self.base.file_size += hash_file.file_size() as i64;
        }

        StoreReadResult::ReadSuccess
    }

    /// The full update of `ReadFromDiskInternal`: the checksum is checked later.
    fn process_full_update_for_read(&mut self, response: &ListUpdateResponse) -> ApplyUpdateResult {
        self.process_full_update(READ_FROM_DISK, response, true)
    }

    /// `ConvertExtensionsBlocklistFromV5ToV4`: converts the 16-byte extension
    /// hashes of the V5 hash file to the 32-character IDs of the V4 file.
    ///
    /// `checksum_sha256` is the expected V5 checksum, if there is one. On success
    /// it is replaced by the checksum of the V4 data. Returns the granular result.
    pub fn convert_extensions_blocklist_from_v5_to_v4(
        &self,
        v5_hash_file_path: &Path,
        v4_hash_file_path: &Path,
        checksum_sha256: Option<&mut Vec<u8>>,
        file_size: &mut u64,
    ) -> ConvertExtensionBlocklistV5ToV4Result {
        let Ok(v5_data) = fs::read(v5_hash_file_path) else {
            return ConvertExtensionBlocklistV5ToV4Result::ReadV5Failed;
        };

        // The V5 checksum is verified if it was given and is not empty. A missing
        // checksum is allowed, as V4 allows it.
        if let Some(checksum) = checksum_sha256.as_deref() {
            if !checksum.is_empty() {
                let calculated = self.sha256(&v5_data);
                if checksum.len() != SHA256_SIZE || checksum != calculated.as_slice() {
                    return ConvertExtensionBlocklistV5ToV4Result::V5ChecksumMismatch;
                }
            }
        }
        if v5_data.len() % 16 != 0 {
            return ConvertExtensionBlocklistV5ToV4Result::InvalidFileSize;
        }
        let mut v4_id_data: Vec<u8> = Vec::with_capacity(v5_data.len() * 2);
        for chunk in v5_data.chunks_exact(16) {
            v4_id_data.extend_from_slice(generate_id_from_hash(chunk).as_bytes());
        }
        if fs::write(v4_hash_file_path, &v4_id_data).is_err() {
            return ConvertExtensionBlocklistV5ToV4Result::WriteV4Failed;
        }
        *file_size = v4_id_data.len() as u64;

        if let Some(checksum) = checksum_sha256 {
            if !checksum.is_empty() {
                let v4_checksum = self.sha256(&v4_id_data);
                checksum.clear();
                checksum.extend_from_slice(&v4_checksum);
            }
        }

        ConvertExtensionBlocklistV5ToV4Result::Success
    }

    /// The SHA-256 of `data`, through the primitives of the store.
    fn sha256(&self, data: &[u8]) -> [u8; SHA256_SIZE] {
        crypto_s1::hash::sha256(self.primitives.as_ref(), data)
    }

    /// `MigrateFromV5`: converts the V5 store file at `v5_store_path` to a V4 file.
    /// On failure the V5 files and the temporary file are deleted.
    fn migrate_from_v5(&self, v5_store_path: &Path) -> V5ToV4MigrationResult {
        let mut cleanup = MigrationCleanup {
            v5_store_path: v5_store_path.to_path_buf(),
            v5_hash_file_path: None,
            v4_hash_file_path: None,
            temp_store_path: add_extension(&self.base.store_path, "tmp"),
            migration_succeeded: false,
        };

        // Parse and validate the existing V5 store file.
        let mut v5_file_format = V5StoreFileFormat::default();
        let mut v5_file_size: i64 = 0;
        let validation_result = parse_and_validate_v5_store_file_format(
            v5_store_path,
            &mut v5_file_format,
            Some(&mut v5_file_size),
        );
        if validation_result != V5StoreReadResult::ReadSuccess {
            histograms().record(
                "SafeBrowsing.V4Store.V5ToV4Migration.V5ReadFailureReason",
                validation_result as i64,
            );
            return V5ToV4MigrationResult::ReadV5Failed;
        }

        let magic_number = v5_file_format.magic_number();
        let list_details = v5_file_format
            .list_details
            .get_or_insert_with(Default::default);
        let v4_prefix_size = if self.is_extensions_blocklist {
            V4_EXTENSION_ID_PREFIX_SIZE
        } else {
            self.v5_prefix_size
        };
        let mut file_size: u64 = 0;
        let mut v4_checksum: Option<Vec<u8>> =
            if list_details.has_checksum() && list_details.checksum().has_sha256() {
                Some(list_details.checksum().sha256().to_vec())
            } else {
                None
            };

        let mut v4_ext = String::new();
        // Move the V5 hash file to the V4 path if it exists.
        if list_details.has_hash_file() {
            let hash_file = list_details.hash_file();
            // Used by the cleanup, so it is set as soon as the extension is known.
            let v5_hash_file_path = get_hash_file_path(v5_store_path, hash_file.extension());
            cleanup.v5_hash_file_path = Some(v5_hash_file_path.clone());

            if hash_file.file_size() % (self.v5_prefix_size as u64) != 0 {
                return V5ToV4MigrationResult::PrefixSizeMismatchFailure;
            }
            // The new V4 hash file's path.
            file_size = hash_file.file_size();
            v4_ext = format!("{}_{}", v4_prefix_size, hash_file.extension());
            let v4_hash_file_path = get_hash_file_path(&self.base.store_path, &v4_ext);
            cleanup.v4_hash_file_path = Some(v4_hash_file_path.clone());

            if !v5_hash_file_path.exists() {
                return V5ToV4MigrationResult::HashFileMissingFailure;
            }

            // Write to the new hash file.
            if self.is_extensions_blocklist {
                // The 16-byte extension hashes become length-32 IDs, and the V5
                // hash file is deleted.
                let result = self.convert_extensions_blocklist_from_v5_to_v4(
                    &v5_hash_file_path,
                    &v4_hash_file_path,
                    v4_checksum.as_mut(),
                    &mut file_size,
                );
                histograms().record(
                    "SafeBrowsing.V4Store.ConvertExtensionBlocklistV5ToV4Result",
                    result as i64,
                );
                if result != ConvertExtensionBlocklistV5ToV4Result::Success {
                    return V5ToV4MigrationResult::ExtensionBlocklistMigrationFailed;
                }
                delete_file(&v5_hash_file_path);
            } else if fs::rename(&v5_hash_file_path, &v4_hash_file_path).is_err() {
                // For the other blocklists the V5 hash file is renamed to V4.
                return V5ToV4MigrationResult::RenameHashFileFailure;
            }
        }

        // Construct the new V4 store file format.
        let mut v4_file_format = V4StoreFileFormat {
            magic_number: Some(magic_number),
            version_number: Some(V4_FILE_VERSION),
            ..V4StoreFileFormat::default()
        };

        let mut response = ListUpdateResponse::default();
        if list_details.has_version() {
            response.new_client_state = Some(list_details.version().to_vec());
        }
        if let Some(sha256) = v4_checksum.take() {
            response.checksum = Some(Checksum {
                sha256: Some(sha256),
                ..Checksum::default()
            });
        }
        response.response_type = Some(ResponseType::FULL_UPDATE);
        v4_file_format.list_update_response = Some(response);

        if list_details.has_hash_file() {
            v4_file_format.hash_files.push(HashFile {
                prefix_size: Some(v4_prefix_size as i32),
                extension: Some(v4_ext),
                file_size: Some(file_size),
                ..HashFile::default()
            });
        }

        // Serialize and write the new V4 proto to disk. Encoding cannot fail.
        let serialized = v4_file_format.encode();
        if fs::write(&cleanup.temp_store_path, &serialized).is_err() {
            return V5ToV4MigrationResult::WriteV4FileFailure;
        }

        if fs::rename(&cleanup.temp_store_path, &self.base.store_path).is_err() {
            return V5ToV4MigrationResult::RenameV4StoreFileFailure;
        }

        cleanup.migration_succeeded = true;

        // Delete the old V5 store file.
        delete_file(v5_store_path);

        V5ToV4MigrationResult::V5ToV4MigrationSucceeded
    }

    /// `WipeV5Store`: deletes the V5 store file and its hash file. Returns whether
    /// both are gone.
    fn wipe_v5_store(&self, v5_store_path: &Path) -> bool {
        let mut v5_file_format = V5StoreFileFormat::default();
        let mut hash_delete_success = true;
        if parse_and_validate_v5_store_file_format(v5_store_path, &mut v5_file_format, None)
            == V5StoreReadResult::ReadSuccess
        {
            let list_details = v5_file_format.list_details();
            if list_details.has_hash_file() {
                let v5_hash_file_path =
                    get_hash_file_path(v5_store_path, list_details.hash_file().extension());
                hash_delete_success = delete_file(&v5_hash_file_path);
            }
        }
        let store_delete_success = delete_file(v5_store_path);
        hash_delete_success && store_delete_success
    }

    /// `WriteToDisk(checksum)`: writes the store with `checksum` and the state.
    fn write_to_disk_checksum(&mut self, checksum: Checksum) -> StoreWriteResult {
        let mut file_format = V4StoreFileFormat {
            list_update_response: Some(ListUpdateResponse {
                checksum: Some(checksum),
                new_client_state: Some(self.state_bytes.clone()),
                response_type: Some(ResponseType::FULL_UPDATE),
                ..ListUpdateResponse::default()
            }),
            ..V4StoreFileFormat::default()
        };
        self.write_to_disk_file_format(&mut file_format)
    }

    /// `WriteToDisk(file_format)`: writes the hash prefixes and `file_format` to
    /// the store file, and updates the file size.
    fn write_to_disk_file_format(
        &mut self,
        file_format: &mut V4StoreFileFormat,
    ) -> StoreWriteResult {
        let store_path = self.base.store_path.clone();
        // As in C++, the sizes and the hash files are read after the container
        // has written its hash files into `file_format`, so the hash file
        // sizes are added below, once the write has returned.
        let result = write_to_disk_loop(
            &store_path.clone(),
            file_format,
            self.hash_prefix_map.as_mut(),
            |format: &mut V4StoreFileFormat| {
                format.magic_number = Some(FILE_MAGIC);
                format.version_number = Some(V4_FILE_VERSION);
            },
            |temp_file: &Path| {
                delete_file(temp_file);
            },
            || 0,
        );

        match result {
            Ok(written) => {
                let hash_files_size: i64 = file_format
                    .hash_files
                    .iter()
                    .map(|hash_file| hash_file.file_size() as i64)
                    .sum();
                // The file was written correctly, so its size is known.
                self.base.file_size = written + hash_files_size;
                StoreWriteResult::WriteSuccess
            }
            Err(error) => {
                // The hash files that the write created are deleted too.
                for hash_file in &file_format.hash_files {
                    delete_file(&get_hash_file_path(&store_path, hash_file.extension()));
                }
                match error {
                    SbStoreWriteResult::UnexpectedBytesWrittenFailure => {
                        StoreWriteResult::UnexpectedBytesWrittenFailure
                    }
                    SbStoreWriteResult::UnexpectedWriteFailure => {
                        StoreWriteResult::UnexpectedWriteFailure
                    }
                    SbStoreWriteResult::UnableToRenameFailure => {
                        StoreWriteResult::UnableToRenameFailure
                    }
                }
            }
        }
    }

    fn verify_checksum_fast(&self, map_view: &HashPrefixMapView<'_>) -> bool {
        let mut checksum_ctx = Hasher::new(self.primitives.as_ref(), HashKind::Sha256);
        let (_, prefixes) = map_view.iter().next().expect("the map has one size");
        checksum_ctx.update(prefixes);

        let mut checksum = [0u8; SHA256_SIZE];
        checksum_ctx.finish(&mut checksum);
        if self.expected_checksum.as_slice() != checksum.as_slice() {
            record_apply_update_result(
                READ_FROM_DISK,
                ApplyUpdateResult::ChecksumMismatchFailure,
                &self.base.store_path,
            );
            return false;
        }
        true
    }
}

/// The cleanup of a migration that fails: it deletes the V5 store, the V5 and V4
/// hash files, and the temporary file. C++ `absl::Cleanup` of `MigrateFromV5`.
struct MigrationCleanup {
    v5_store_path: PathBuf,
    v5_hash_file_path: Option<PathBuf>,
    v4_hash_file_path: Option<PathBuf>,
    temp_store_path: PathBuf,
    migration_succeeded: bool,
}

impl Drop for MigrationCleanup {
    fn drop(&mut self) {
        if self.migration_succeeded {
            return;
        }
        delete_file(&self.v5_store_path);
        if let Some(path) = &self.v5_hash_file_path {
            delete_file(path);
        }
        if let Some(path) = &self.v4_hash_file_path {
            delete_file(path);
        }
        delete_file(&self.temp_store_path);
    }
}

fn record_decode_additions_result(base_metric: &str, result: V4DecodeResult, file_path: &Path) {
    record_enum_with_and_without_suffix(
        &format!("{base_metric}{DECODE_ADDITIONS}"),
        result as i64,
        file_path,
    );
}

fn record_decode_removals_result(base_metric: &str, result: V4DecodeResult, file_path: &Path) {
    record_enum_with_and_without_suffix(
        &format!("{base_metric}{DECODE_REMOVALS}"),
        result as i64,
        file_path,
    );
}

impl SbStore for V4Store {
    fn base(&self) -> &SbStoreBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SbStoreBase {
        &mut self.base
    }

    fn get_paths_in_use(&self) -> Vec<PathBuf> {
        let mut paths = vec![self.base.store_path.clone()];
        paths.extend(self.hash_prefix_map.get_paths());
        paths
    }

    fn reset(&mut self) {
        self.expected_checksum.clear();
        self.hash_prefix_map.clear();
        self.set_state(&[]);
    }

    fn verify_checksum(&mut self) -> bool {
        let timer = Instant::now();
        if self.base.has_valid_data {
            let empty = self.expected_checksum.is_empty();
            let suffix = get_uma_suffix_for_store(&self.base.store_path);
            histograms().record(
                &format!("SafeBrowsing.V4Store.VerifyChecksum.ValidStoreChecksumEmpty{suffix}"),
                i64::from(empty),
            );
            histograms().record(
                "SafeBrowsing.V4Store.VerifyChecksum.ValidStoreChecksumEmpty",
                i64::from(empty),
            );
        }
        if self.expected_checksum.is_empty() {
            // Nothing to check here folks!
            return true;
        }
        let result = {
            let map_view = self.hash_prefix_map.view();
            if map_view.len() == 1 {
                self.verify_checksum_fast(&map_view)
            } else {
                self.verify_checksum_general(&map_view)
            }
        };
        // `RecordVerifyChecksumDuration(TimeDelta)` records both the read-from-disk
        // histogram and the SBReadFromDisk histogram.
        record_verify_checksum_duration(READ_FROM_DISK, timer.elapsed());
        record_verify_checksum_duration(SB_READ_FROM_DISK, timer.elapsed());
        result
    }

    fn apply_update(
        &mut self,
        response: Box<SbUpdateResponse>,
        runner: Rc<dyn SequencedTaskRunner>,
        callback: UpdatedStoreReadyCallback,
    ) {
        let Some(v4_response) = response.v4_response else {
            panic!("the update response has no V4 response");
        };
        let timer = Instant::now();
        let is_full_update = v4_response.response_type() == ResponseType::FULL_UPDATE;
        let category = if self.is_first_update_after_v5_migration {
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
        self.is_first_update_after_v5_migration = false;
        self.is_new_database = false;

        let mut new_store = V4Store::new(
            self.primitives.clone(),
            self.base.task_runner.clone(),
            &self.base.store_path,
            self.v5_prefix_size,
            self.is_eligible_for_migration,
            self.is_extensions_blocklist,
            self.base.file_size,
        );
        let (metric, apply_update_type, apply_update_result) =
            if v4_response.response_type() == ResponseType::PARTIAL_UPDATE {
                let result = new_store.process_partial_update_and_write_to_disk(
                    PROCESS_PARTIAL_UPDATE,
                    &self.hash_prefix_map.view(),
                    v4_response,
                );
                (
                    Some(PROCESS_PARTIAL_UPDATE),
                    ApplyUpdateType::Partial,
                    result,
                )
            } else if is_full_update {
                let result = new_store
                    .process_full_update_and_write_to_disk(PROCESS_FULL_UPDATE, v4_response);
                (Some(PROCESS_FULL_UPDATE), ApplyUpdateType::Full, result)
            } else {
                (
                    None,
                    ApplyUpdateType::Invalid,
                    ApplyUpdateResult::UnexpectedResponseTypeFailure,
                )
            };

        let new_store = if apply_update_result == ApplyUpdateResult::ApplyUpdateSuccess {
            new_store.base.has_valid_data = true;
            new_store.last_apply_update_result = Some(apply_update_result);
            new_store.base.last_apply_update_time_millis = time_now();
            new_store.checks_attempted = self.checks_attempted;
            Some(new_store)
        } else {
            None
        };

        // Record the state of the update to be shown in the Safe Browsing page.
        self.last_apply_update_result = Some(apply_update_result);
        histograms().record(
            "SafeBrowsing.V4ProcessUpdate.UpdateType",
            apply_update_type as i64,
        );
        if let Some(metric) = metric {
            record_apply_update_result(metric, apply_update_result, &self.base.store_path);
            record_apply_update_duration(metric, timer.elapsed());
        }

        // Posting the task is the last thing to do, as in C++.
        let deleter_runner = self.base.task_runner.clone();
        let store: Option<SbStorePtr> = new_store
            .map(|store| SbStorePtr::new(Box::new(store), SbStoreDeleter::new(deleter_runner)));
        runner.post_task(Box::new(move || callback(store)));
    }

    fn get_matching_hash_prefix(&mut self, full_hash: &[u8]) -> HashPrefixStr {
        // The store returns any one matching prefix when several match.
        self.checks_attempted += 1;
        self.hash_prefix_map.get_matching_hash_prefix(full_hash)
    }

    fn get_store_state(&self) -> &str {
        &self.state
    }

    /// `V4Store::CollectStoreInfo`: the base information, then the update status,
    /// the checks attempted and the prefix sets.
    fn collect_store_info(&self, store_info: &mut StoreInfo) {
        collect_base_store_info(self, store_info);
        // An unset status is APPLY_UPDATE_RESULT_MAX, which is one past the last
        // value of the enum.
        let status = self
            .last_apply_update_result
            .map_or(APPLY_UPDATE_RESULT_MAX, |result| result as i32);
        store_info.v4_update_status = Some(status);
        // The C++ size_t is narrowed to the uint32 of the proto, as it is there.
        store_info.checks_attempted = Some(self.checks_attempted as u32);
        self.hash_prefix_map
            .get_prefix_info(&mut store_info.prefix_sets);
    }

    fn get_metric_prefix(&self) -> String {
        "SafeBrowsing.V4Store".to_owned()
    }
}

/// C++ `APPLY_UPDATE_RESULT_MAX`: the value of the enum after its last entry.
const APPLY_UPDATE_RESULT_MAX: i32 = 15;

/// The part of `SBStore::CollectStoreInfo` that `V4Store` calls first: the file
/// name, the file size, the state and the last update time. The base function
/// is a default method of the trait, which an override cannot call, so it is
/// written out here.
fn collect_base_store_info(store: &V4Store, store_info: &mut StoreInfo) {
    let base = store.base();
    let suffix = get_uma_suffix_for_store(&base.store_path);
    // Strip the '.' at the front.
    store_info.file_name = Some(suffix.get(1..).unwrap_or_default().to_owned());
    store_info.file_size_bytes = Some(base.file_size);
    store_info.state = Some(store.get_store_state().to_owned());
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

/// C++ `operator<<(std::ostream&, const V4Store&)`: writes `DebugString()`.
impl std::fmt::Display for V4Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.debug_string())
    }
}

impl V4Store {
    /// `VerifyChecksum` for a map with more than one prefix size: the prefixes
    /// are hashed in dictionary order, as the C++ code does.
    fn verify_checksum_general(&self, map_view: &HashPrefixMapView<'_>) -> bool {
        let mut iterator_map = IteratorMap::new();
        Self::initialize_iterator_map(map_view, &mut iterator_map);
        let mut next_smallest_prefix = HashPrefixStr::new();
        let mut has_unmerged = Self::get_next_smallest_unmerged_prefix(
            map_view,
            &iterator_map,
            &mut next_smallest_prefix,
        );
        let mut checksum_ctx = Hasher::new(self.primitives.as_ref(), HashKind::Sha256);
        while has_unmerged {
            let size = next_smallest_prefix.len();
            if let Some(offset) = iterator_map.get_mut(&size) {
                *offset += size;
            }
            checksum_ctx.update(&next_smallest_prefix);
            has_unmerged = Self::get_next_smallest_unmerged_prefix(
                map_view,
                &iterator_map,
                &mut next_smallest_prefix,
            );
        }
        let mut checksum = [0u8; SHA256_SIZE];
        checksum_ctx.finish(&mut checksum);
        if self.expected_checksum.as_slice() != checksum.as_slice() {
            record_apply_update_result(
                READ_FROM_DISK,
                ApplyUpdateResult::ChecksumMismatchFailure,
                &self.base.store_path,
            );
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests;
