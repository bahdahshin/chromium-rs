// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/cross_origin_storage/cross_origin_storage_registry.{h,cc}`.
//!
//! The C++ keeps the disk and the metadata on a blocking sequence
//! (`base::SequenceBound<StorageBackend>`), and posts the callbacks back to the
//! UI thread. Here the backend runs on its own [`TaskQueue`], and the callbacks
//! are posted to the UI [`TaskQueue`] given at construction. Nothing runs in
//! the call that starts an operation.
//!
//! Differences from the C++:
//! - `base::ImportantFileWriter` writes the metadata at once, through a
//!   temporary file and a rename, instead of after the commit interval.
//! - The total disk space is passed in by the caller, since the standard
//!   library cannot read it (`base::SysInfo::AmountOfTotalDiskSpace`).
//! - The staging file name is a random version 4 style UUID from the standard
//!   library's random state, not `base::Uuid::GenerateRandomV4`.
//! - The `BrowserContext` user data is the `cos_registry` slot of
//!   [`CrossOriginStorageBrowserContext`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, List, Value};
use content_browser_s1::cross_origin_storage_types::{
    cos_constants, CrossOriginStorageAccessSpec, CrossOriginStorageAlgorithm,
    CrossOriginStorageHash, CrossOriginStorageStatus,
};
use content_public_s6::cross_origin_storage_staging_writer::{
    CrossOriginStorageStagingWriter, OsStagingFile, StagingEnvironment, StagingWriterResult,
};
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s6::is_potentially_trustworthy::{is_origin_potentially_trustworthy, TrustworthyDeps};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `kUserDataKey`, the name of the user data of the browser context.
pub const USER_DATA_KEY: &str = "cross_origin_storage_registry";
/// `kRootDirectoryName`.
pub const ROOT_DIRECTORY_NAME: &str = "CrossOriginStorage";
/// `kMetadataFileName`.
pub const METADATA_FILE_NAME: &str = "metadata.json";
/// `kBlobsDirectoryName`.
pub const BLOBS_DIRECTORY_NAME: &str = "blobs";
/// `kStagingDirectoryName`.
pub const STAGING_DIRECTORY_NAME: &str = "staging";
/// `kStagingExtension`.
pub const STAGING_EXTENSION: &str = ".tmp";
/// `kMetadataVersionKey`.
const METADATA_VERSION_KEY: &str = "version";
/// `kMetadataEntriesKey`.
const METADATA_ENTRIES_KEY: &str = "entries";
/// `kMetadataLastAccessTimeKey`.
const METADATA_LAST_ACCESS_TIME_KEY: &str = "last_access_time";
/// `kMetadataStoringOriginsKey`.
const METADATA_STORING_ORIGINS_KEY: &str = "storing_origins";
/// `kMetadataAnyOriginKey`.
const METADATA_ANY_ORIGIN_KEY: &str = "any_origin";
/// `kMetadataAllowedOriginsKey`.
const METADATA_ALLOWED_ORIGINS_KEY: &str = "allowed_origins";
/// `kMetadataVersion`.
const METADATA_VERSION: i32 = 1;

/// Microseconds from 1601-01-01 (the Windows epoch) to the Unix epoch.
const WINDOWS_EPOCH_OFFSET_MICROS: i64 = 11_644_473_600 * 1_000_000;

/// `IsHashOnPublicHashList(hash)`.
///
/// The Public Hash List is not shipped yet, so every hash counts as listed.
fn is_hash_on_public_hash_list(_hash: &CrossOriginStorageHash) -> bool {
    true
}

/// `AlgorithmToName(algorithm)`.
fn algorithm_to_name(algorithm: CrossOriginStorageAlgorithm) -> &'static str {
    match algorithm {
        CrossOriginStorageAlgorithm::Sha256 => "sha256",
    }
}

/// `AlgorithmFromName(name)`.
fn algorithm_from_name(name: &str) -> Option<CrossOriginStorageAlgorithm> {
    if name == "sha256" {
        return Some(CrossOriginStorageAlgorithm::Sha256);
    }
    None
}

/// `BlobsDirectoryForAlgorithm(root, algorithm)`.
fn blobs_directory_for_algorithm(root: &Path, algorithm: CrossOriginStorageAlgorithm) -> PathBuf {
    root.join(BLOBS_DIRECTORY_NAME)
        .join(algorithm_to_name(algorithm))
}

/// `base::Time::Now()`, in microseconds from the Windows epoch.
fn now_windows_micros() -> i64 {
    let unix_micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    unix_micros.saturating_add(WINDOWS_EPOCH_OFFSET_MICROS)
}

/// A name for a staging file: a UUID of version 4 layout, with 32 lowercase hex
/// digits from the standard library's random state.
fn random_uuid_string() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut hex = String::with_capacity(32);
    for _ in 0..2 {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u64(now_windows_micros() as u64);
        hex.push_str(&format!("{:016x}", hasher.finish()));
    }
    format!(
        "{}-{}-4{}-8{}-{}",
        hex.get(0..8).unwrap_or_default(),
        hex.get(8..12).unwrap_or_default(),
        hex.get(13..16).unwrap_or_default(),
        hex.get(17..20).unwrap_or_default(),
        hex.get(20..32).unwrap_or_default(),
    )
}

/// `CrossOriginStorageOpenResult`: the result of a read request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossOriginStorageOpenResult {
    /// `status`; `OperationFailed` unless set.
    pub status: CrossOriginStorageStatus,
    /// Path of the committed resource. The browser registers a blob against it,
    /// so the renderer never learns the path.
    pub path: PathBuf,
    /// Size of the resource in bytes.
    pub size: i64,
}

impl Default for CrossOriginStorageOpenResult {
    fn default() -> Self {
        Self {
            status: CrossOriginStorageStatus::OperationFailed,
            path: PathBuf::new(),
            size: 0,
        }
    }
}

/// `StorageBackend::EntryMetadata`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct EntryMetadata {
    /// Microseconds from the Windows epoch.
    last_access_time: i64,
    /// Origins that have stored this content, in insertion order.
    storing_origins: Vec<Origin>,
    /// Readable by any origin (subject to the Public Hash List).
    any_origin: bool,
    /// Origins explicitly named by a storing origin.
    allowed_origins: Vec<Origin>,
}

/// `CrossOriginStorageRegistry::StorageBackend`: all disk access and all
/// metadata of one profile's cache. Lives on the backend queue.
struct StorageBackend<D: TrustworthyDeps> {
    root_directory: PathBuf,
    deps: Rc<D>,
    env: Rc<dyn StagingEnvironment>,
    max_resource_size_bytes: i64,
    initialized: bool,
    metadata: BTreeMap<CrossOriginStorageHash, EntryMetadata>,
}

impl<D: TrustworthyDeps> StorageBackend<D> {
    /// `StorageBackend(root_directory)`, which runs `Initialize()`.
    fn new(
        root_directory: PathBuf,
        deps: Rc<D>,
        env: Rc<dyn StagingEnvironment>,
        total_disk_space: Option<i64>,
    ) -> Self {
        let mut backend = Self {
            root_directory,
            deps,
            env,
            max_resource_size_bytes: cos_constants::MAX_RESOURCE_SIZE_BYTES,
            initialized: false,
            metadata: BTreeMap::new(),
        };
        backend.initialize(total_disk_space);
        backend
    }

    /// `Initialize()`.
    fn initialize(&mut self, total_disk_space: Option<i64>) {
        if fs::create_dir_all(&self.root_directory).is_err()
            || fs::create_dir_all(self.staging_directory()).is_err()
        {
            return;
        }

        // Open item crbug.com/547302825: Track cumulative disk usage per storing
        // origin, enforce free-space checks, and add LRU eviction.
        if let Some(total) = total_disk_space {
            if total > 0 {
                let scaled = (total as f64) * cos_constants::PER_ORIGIN_DISK_SPACE_RATIO;
                // `static_cast<int64_t>` of a value that is below 2^63.
                self.max_resource_size_bytes = scaled as i64;
            }
        }

        // Anything left in staging is from a previous session that was
        // interrupted before committing; it was never readable, so drop it.
        if let Ok(entries) = fs::read_dir(self.staging_directory()) {
            for entry in entries.flatten() {
                if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }

        self.load_metadata();
        self.sweep_unindexed_blobs();
        self.initialized = true;
    }

    /// `SweepUnindexedBlobs()`.
    fn sweep_unindexed_blobs(&mut self) {
        let Ok(alg_dirs) = fs::read_dir(self.root_directory.join(BLOBS_DIRECTORY_NAME)) else {
            return;
        };
        for alg_dir in alg_dirs.flatten() {
            if !alg_dir.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let alg_path = alg_dir.path();
            let algorithm = alg_path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(algorithm_from_name);
            let Ok(blobs) = fs::read_dir(&alg_path) else {
                continue;
            };
            for blob in blobs.flatten() {
                if !blob.file_type().map(|t| t.is_file()).unwrap_or(false) {
                    continue;
                }
                let blob_path = blob.path();
                let hash = algorithm.and_then(|algorithm| {
                    let name = blob.file_name();
                    CrossOriginStorageHash::create(algorithm, name.to_string_lossy().as_bytes())
                });
                match hash {
                    Some(hash) if self.metadata.contains_key(&hash) => {}
                    _ => {
                        let _ = fs::remove_file(blob_path);
                    }
                }
            }
        }
    }

    fn staging_directory(&self) -> PathBuf {
        self.root_directory.join(STAGING_DIRECTORY_NAME)
    }

    /// `StagingDirectory().IsParent(path)`: true when `path` lies below the
    /// staging directory. `FilePath::IsParent` is strict, so the directory
    /// itself is not inside it.
    fn is_inside_staging(&self, path: &Path) -> bool {
        let staging = self.staging_directory();
        path != staging.as_path() && path.starts_with(&staging)
    }

    fn metadata_path(&self) -> PathBuf {
        self.root_directory.join(METADATA_FILE_NAME)
    }

    fn blob_path(&self, hash: &CrossOriginStorageHash) -> PathBuf {
        // `hash.value()` is validated lowercase hex, so it is a safe component.
        blobs_directory_for_algorithm(&self.root_directory, hash.algorithm()).join(hash.value())
    }

    /// `HasReadAccess(metadata, caller, hash)`.
    fn has_read_access(
        &self,
        metadata: &EntryMetadata,
        caller: &Origin,
        hash: &CrossOriginStorageHash,
    ) -> bool {
        if caller.opaque() {
            return false;
        }
        if metadata.storing_origins.contains(caller) {
            return true;
        }
        let graph = self.deps.suffix_set();
        let caller_site = SchemefulSite::from_origin(self.deps.as_ref(), graph, caller);
        for storing_origin in &metadata.storing_origins {
            if caller_site == SchemefulSite::from_origin(self.deps.as_ref(), graph, storing_origin)
            {
                return true;
            }
        }
        for allowed_origin in &metadata.allowed_origins {
            if caller_site == SchemefulSite::from_origin(self.deps.as_ref(), graph, allowed_origin)
            {
                return true;
            }
        }
        if metadata.any_origin {
            return is_hash_on_public_hash_list(hash);
        }
        false
    }

    /// `OpenForRead(hash, caller, update_access_time)`.
    fn open_for_read(
        &mut self,
        hash: CrossOriginStorageHash,
        caller: Origin,
        update_access_time: bool,
    ) -> CrossOriginStorageOpenResult {
        let mut result = CrossOriginStorageOpenResult::default();
        if !self.initialized {
            result.status = CrossOriginStorageStatus::OperationFailed;
            return result;
        }
        let Some(entry) = self.metadata.get(&hash).cloned() else {
            result.status = CrossOriginStorageStatus::NotFound;
            return result;
        };
        // Per the WICG spec, an entry that is not disclosable to the calling
        // origin rejects with NotFoundError, so that callers cannot probe
        // whether another site stored the hash.
        if !self.has_read_access(&entry, &caller, &hash) {
            result.status = CrossOriginStorageStatus::NotFound;
            return result;
        }
        let path = self.blob_path(&hash);
        let Ok(info) = fs::metadata(&path) else {
            self.metadata.remove(&hash);
            self.save_metadata();
            result.status = CrossOriginStorageStatus::NotFound;
            return result;
        };
        if update_access_time {
            if let Some(entry) = self.metadata.get_mut(&hash) {
                entry.last_access_time = now_windows_micros();
            }
            self.save_metadata();
        }
        result.status = CrossOriginStorageStatus::Success;
        result.path = path;
        result.size = i64::try_from(info.len()).unwrap_or(i64::MAX);
        result
    }

    /// Deletes the staging file of `path`, as `base::DeleteFile`.
    fn delete_staging_file(&self, path: &Path) {
        let _ = self.env.delete_file(path);
    }

    /// `Commit(hash, caller, access_spec, staging_result)`.
    fn commit(
        &mut self,
        hash: CrossOriginStorageHash,
        caller: Origin,
        access_spec: CrossOriginStorageAccessSpec,
        mut staging_result: StagingWriterResult,
    ) -> CrossOriginStorageStatus {
        if staging_result.status != CrossOriginStorageStatus::Success {
            let staging_path = staging_result.release_path();
            if !staging_path.as_os_str().is_empty() && self.is_inside_staging(&staging_path) {
                self.delete_staging_file(&staging_path);
            }
            return staging_result.status;
        }

        let staging_path = staging_result.release_path();
        if !self.is_inside_staging(&staging_path) {
            return CrossOriginStorageStatus::OperationFailed;
        }
        if !staging_path.exists() {
            return CrossOriginStorageStatus::OperationFailed;
        }
        if !self.initialized {
            self.delete_staging_file(&staging_path);
            return CrossOriginStorageStatus::OperationFailed;
        }
        if !caller_may_commit(self.deps.as_ref(), &caller) {
            self.delete_staging_file(&staging_path);
            return CrossOriginStorageStatus::InvalidArgument;
        }

        // The bytes that were actually written must hash to the value the caller
        // declared up front. This is what makes the cache content-addressed and
        // safe to share across origins.
        if !hash.matches_digest(&staging_result.digest) {
            self.delete_staging_file(&staging_path);
            return CrossOriginStorageStatus::DataError;
        }

        let final_path = self.blob_path(&hash);
        let Some(parent) = final_path.parent() else {
            self.delete_staging_file(&staging_path);
            return CrossOriginStorageStatus::OperationFailed;
        };
        if fs::create_dir_all(parent).is_err() {
            self.delete_staging_file(&staging_path);
            return CrossOriginStorageStatus::OperationFailed;
        }

        if final_path.exists() {
            // Another origin already contributed byte-identical content, which the
            // digest check above proves. Keep the existing file and drop ours.
            self.delete_staging_file(&staging_path);
        } else {
            if fs::rename(&staging_path, &final_path).is_err() {
                self.delete_staging_file(&staging_path);
                return CrossOriginStorageStatus::OperationFailed;
            }
            // Drop any orphaned metadata left behind if the blob was previously
            // removed from disk, so a new restricted write never inherits stale
            // visibility grants.
            self.metadata.remove(&hash);
        }

        self.record_store(&hash, &caller, &access_spec);
        self.save_metadata();
        CrossOriginStorageStatus::Success
    }

    /// `CreateStagingWriter(algorithm)`: a quarantined staging file, opened for
    /// reading and writing. `None` on failure.
    fn create_staging_writer(
        &mut self,
        algorithm: CrossOriginStorageAlgorithm,
    ) -> Option<CrossOriginStorageStagingWriter<OsStagingFile>> {
        if !self.initialized {
            return None;
        }
        // Initialize() already created this, but a profile directory can be
        // removed underneath a running browser.
        if fs::create_dir_all(self.staging_directory()).is_err() {
            return None;
        }
        let path =
            self.staging_directory()
                .join(format!("{}{}", random_uuid_string(), STAGING_EXTENSION));
        // Created exclusively, so that an existing file is never reused.
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        Some(CrossOriginStorageStagingWriter::new_with_max_size_bytes(
            Rc::clone(&self.env),
            algorithm,
            path,
            OsStagingFile::new(file),
            self.max_resource_size_bytes,
        ))
    }

    /// `RecordStore(hash, caller, access_spec)`.
    fn record_store(
        &mut self,
        hash: &CrossOriginStorageHash,
        caller: &Origin,
        access_spec: &CrossOriginStorageAccessSpec,
    ) {
        let metadata = self.metadata.entry(hash.clone()).or_default();
        metadata.last_access_time = now_windows_micros();
        if !caller.opaque() && !metadata.storing_origins.contains(caller) {
            metadata.storing_origins.push(caller.clone());
        }

        // Sharing scope only ever widens: `any_origin` and `allowed_origins` are
        // independent, additive grants, and `allowed_origins` gives listed origins
        // read access even when the hash is not on the Public Hash List.
        if access_spec.any_origin() {
            metadata.any_origin = true;
            return;
        }
        for origin in access_spec.allowed_origins() {
            if metadata.allowed_origins.contains(origin) {
                continue;
            }
            if metadata.allowed_origins.len() >= cos_constants::MAX_TARGET_ORIGINS_LENGTH {
                // Open item crbug.com/547302825: Surface a truncation signal from Commit().
                break;
            }
            metadata.allowed_origins.push(origin.clone());
        }
    }

    /// `LoadMetadata()`.
    fn load_metadata(&mut self) {
        let path = self.metadata_path();
        if !path.exists() {
            return;
        }
        // The JSON reader rejects bytes that are not UTF-8.
        let Ok(text) = fs::read(&path) else {
            return;
        };
        let Some(root) = String::from_utf8(text)
            .ok()
            .and_then(|text| Value::from_json(&text))
        else {
            return;
        };
        let Some(dict) = root.as_dict() else {
            return;
        };
        let version = dict
            .get(METADATA_VERSION_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0);
        if version != METADATA_VERSION {
            return;
        }
        let Some(entries) = dict.get(METADATA_ENTRIES_KEY).and_then(Value::as_dict) else {
            return;
        };
        for (algorithm_name, algorithm_entries) in entries {
            let Some(algorithm) = algorithm_from_name(algorithm_name) else {
                continue;
            };
            let Some(algorithm_entries) = algorithm_entries.as_dict() else {
                continue;
            };
            for (hex, value) in algorithm_entries {
                let Some(hash) = CrossOriginStorageHash::create(algorithm, hex.as_bytes()) else {
                    continue;
                };
                let Some(entry_dict) = value.as_dict() else {
                    continue;
                };
                let mut metadata = EntryMetadata::default();
                if let Some(time) = entry_dict
                    .get(METADATA_LAST_ACCESS_TIME_KEY)
                    .and_then(Value::as_str)
                {
                    if let Ok(micros) = time.parse::<i64>() {
                        metadata.last_access_time = micros;
                    }
                }
                metadata.any_origin = entry_dict
                    .get(METADATA_ANY_ORIGIN_KEY)
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.read_origin_list(
                    entry_dict.get(METADATA_STORING_ORIGINS_KEY),
                    0,
                    &mut metadata.storing_origins,
                );
                self.read_origin_list(
                    entry_dict.get(METADATA_ALLOWED_ORIGINS_KEY),
                    cos_constants::MAX_TARGET_ORIGINS_LENGTH,
                    &mut metadata.allowed_origins,
                );
                self.metadata.entry(hash).or_insert(metadata);
            }
        }
    }

    /// `ReadOriginList(list, max_length, out)`: adds the unique potentially
    /// trustworthy http(s) origins of `list`. When `max_length` is non-zero,
    /// stops once `out` holds `max_length` origins.
    fn read_origin_list(&self, list: Option<&Value>, max_length: usize, out: &mut Vec<Origin>) {
        let Some(list) = list.and_then(Value::as_list) else {
            return;
        };
        for value in list {
            if max_length > 0 && out.len() >= max_length {
                break;
            }
            let Some(text) = value.as_str() else {
                continue;
            };
            let gurl: GURL = url_parse_s1::gurl(text);
            if !gurl.is_valid() || !gurl.scheme_is_http_or_https() {
                continue;
            }
            let origin = Origin::create(self.deps.as_ref(), &gurl);
            if is_origin_potentially_trustworthy(self.deps.as_ref(), &origin)
                && !out.contains(&origin)
            {
                out.push(origin);
            }
        }
    }

    /// `ToValueList(origins)`.
    fn to_value_list(origins: &[Origin]) -> List {
        origins
            .iter()
            .map(|origin| Value::String(String::from_utf8_lossy(&origin.serialize()).into_owned()))
            .collect()
    }

    /// `SerializeData()`: the metadata as JSON.
    fn serialize_metadata(&self) -> String {
        let mut entries = Dict::new();
        for (hash, metadata) in &self.metadata {
            let mut entry = Dict::new();
            entry.insert(
                METADATA_LAST_ACCESS_TIME_KEY.to_owned(),
                Value::String(metadata.last_access_time.to_string()),
            );
            entry.insert(
                METADATA_STORING_ORIGINS_KEY.to_owned(),
                Value::List(Self::to_value_list(&metadata.storing_origins)),
            );
            entry.insert(
                METADATA_ANY_ORIGIN_KEY.to_owned(),
                Value::Bool(metadata.any_origin),
            );
            entry.insert(
                METADATA_ALLOWED_ORIGINS_KEY.to_owned(),
                Value::List(Self::to_value_list(&metadata.allowed_origins)),
            );
            let algorithm_entries = entries
                .entry(algorithm_to_name(hash.algorithm()).to_owned())
                .or_insert_with(|| Value::Dict(Dict::new()));
            if let Value::Dict(algorithm_entries) = algorithm_entries {
                algorithm_entries.insert(hash.value().to_owned(), Value::Dict(entry));
            }
        }
        let mut root = Dict::new();
        root.insert(
            METADATA_VERSION_KEY.to_owned(),
            Value::Int(METADATA_VERSION),
        );
        root.insert(METADATA_ENTRIES_KEY.to_owned(), Value::Dict(entries));
        Value::Dict(root).to_json()
    }

    /// `SaveMetadata()`: writes the serialized metadata through a temporary
    /// file and a rename.
    fn save_metadata(&mut self) {
        let json = self.serialize_metadata();
        let path = self.metadata_path();
        let temporary = path.with_extension("json.tmp");
        let written = fs::File::create(&temporary).and_then(|mut file| {
            file.write_all(json.as_bytes())?;
            file.sync_all()
        });
        if written.is_err() || fs::rename(&temporary, &path).is_err() {
            let _ = fs::remove_file(&temporary);
        }
    }
}

/// The trustworthiness test of `Commit`: the caller must be an http(s) origin
/// that is potentially trustworthy.
fn caller_may_commit<D: TrustworthyDeps>(deps: &D, caller: &Origin) -> bool {
    !caller.opaque()
        && caller.get_url(deps).scheme_is_http_or_https()
        && is_origin_potentially_trustworthy(deps, caller)
}

/// The browser context parts that the registry reads and stores.
pub trait CrossOriginStorageBrowserContext {
    /// `GetPath()`: the profile directory.
    fn get_path(&self) -> PathBuf;
    /// `IsOffTheRecord()`.
    fn is_off_the_record(&self) -> bool;
    /// The `SupportsUserData` slot of the registry.
    fn cos_registry_slot(&self) -> &RefCell<Option<Rc<CrossOriginStorageRegistry>>>;
}

/// `content::CrossOriginStorageRegistry`: the Cross-Origin Storage cache of one
/// profile. Public methods run on the UI queue; all disk access and all
/// metadata live on the backend queue.
pub struct CrossOriginStorageRegistry {
    ui_queue: Rc<TaskQueue>,
    backend_queue: TaskQueue,
    backend: Rc<RefCell<Option<Box<dyn BackendOps>>>>,
    weak_self: Weak<CrossOriginStorageRegistry>,
}

/// Backend operations, erased over the deps type so that the registry is not
/// generic.
trait BackendOps {
    fn open_for_read(
        &mut self,
        hash: CrossOriginStorageHash,
        caller: Origin,
        update_access_time: bool,
    ) -> CrossOriginStorageOpenResult;
    fn commit(
        &mut self,
        hash: CrossOriginStorageHash,
        caller: Origin,
        access_spec: CrossOriginStorageAccessSpec,
        staging_result: StagingWriterResult,
    ) -> CrossOriginStorageStatus;
    fn create_staging_writer(
        &mut self,
        algorithm: CrossOriginStorageAlgorithm,
    ) -> Option<CrossOriginStorageStagingWriter<OsStagingFile>>;
}

impl<D: TrustworthyDeps> BackendOps for StorageBackend<D> {
    fn open_for_read(
        &mut self,
        hash: CrossOriginStorageHash,
        caller: Origin,
        update_access_time: bool,
    ) -> CrossOriginStorageOpenResult {
        StorageBackend::open_for_read(self, hash, caller, update_access_time)
    }

    fn commit(
        &mut self,
        hash: CrossOriginStorageHash,
        caller: Origin,
        access_spec: CrossOriginStorageAccessSpec,
        staging_result: StagingWriterResult,
    ) -> CrossOriginStorageStatus {
        StorageBackend::commit(self, hash, caller, access_spec, staging_result)
    }

    fn create_staging_writer(
        &mut self,
        algorithm: CrossOriginStorageAlgorithm,
    ) -> Option<CrossOriginStorageStagingWriter<OsStagingFile>> {
        StorageBackend::create_staging_writer(self, algorithm)
    }
}

/// `CrossOriginStorageRegistry::CreateStagingWriterCallback`.
pub type CreateStagingWriterCallback =
    Box<dyn FnOnce(Option<CrossOriginStorageStagingWriter<OsStagingFile>>)>;

impl CrossOriginStorageRegistry {
    /// `GetOrCreateForBrowserContext(browser_context)`: the registry of the
    /// profile, created on first use. `None` for off-the-record profiles and for
    /// a profile without a path.
    pub fn get_or_create_for_browser_context<C, D>(
        browser_context: &C,
        deps: Rc<D>,
        env: Rc<dyn StagingEnvironment>,
        ui_queue: Rc<TaskQueue>,
        total_disk_space: Option<i64>,
    ) -> Option<Rc<CrossOriginStorageRegistry>>
    where
        C: CrossOriginStorageBrowserContext,
        D: TrustworthyDeps + 'static,
    {
        if let Some(existing) = browser_context.cos_registry_slot().borrow().as_ref() {
            return Some(Rc::clone(existing));
        }

        let profile_path = browser_context.get_path();
        if browser_context.is_off_the_record() || profile_path.as_os_str().is_empty() {
            // Off-the-record profiles return their parent regular profile's directory
            // from GetPath(). Returning nullptr avoids sharing the regular profile
            // cache, leaking browsing state, or creating an Incognito mode oracle.
            return None;
        }

        let registry = Self::new(
            profile_path.join(ROOT_DIRECTORY_NAME),
            deps,
            env,
            ui_queue,
            total_disk_space,
        );
        *browser_context.cos_registry_slot().borrow_mut() = Some(Rc::clone(&registry));
        Some(registry)
    }

    /// `CrossOriginStorageRegistry(root_directory)`. The backend is initialized
    /// on the backend queue, so run [`Self::backend_queue`] before the first
    /// use that needs the files on disk.
    pub fn new<D: TrustworthyDeps + 'static>(
        root_directory: PathBuf,
        deps: Rc<D>,
        env: Rc<dyn StagingEnvironment>,
        ui_queue: Rc<TaskQueue>,
        total_disk_space: Option<i64>,
    ) -> Rc<Self> {
        let backend_queue = TaskQueue::default();
        let backend: Rc<RefCell<Option<Box<dyn BackendOps>>>> = Rc::new(RefCell::new(None));
        let backend_slot = Rc::clone(&backend);
        backend_queue.post(move || {
            let created = StorageBackend::new(root_directory, deps, env, total_disk_space);
            *backend_slot.borrow_mut() = Some(Box::new(created));
        });
        Rc::new_cyclic(|weak| Self {
            ui_queue,
            backend_queue,
            backend,
            weak_self: weak.clone(),
        })
    }

    /// The queue of the backend. Its tasks run when it is pumped.
    pub fn backend_queue(&self) -> &TaskQueue {
        &self.backend_queue
    }

    /// `OpenForRead(hash, caller, update_access_time, callback)`.
    pub fn open_for_read(
        &self,
        hash: CrossOriginStorageHash,
        caller: Origin,
        update_access_time: bool,
        callback: Box<dyn FnOnce(CrossOriginStorageOpenResult)>,
    ) {
        let backend = Rc::clone(&self.backend);
        let ui = Rc::clone(&self.ui_queue);
        self.backend_queue.post(move || {
            let result = match backend.borrow_mut().as_mut() {
                Some(backend) => backend.open_for_read(hash, caller, update_access_time),
                None => CrossOriginStorageOpenResult::default(),
            };
            ui.post(move || callback(result));
        });
    }

    /// `Commit(hash, caller, access_spec, staging_result, callback)`.
    pub fn commit(
        &self,
        hash: CrossOriginStorageHash,
        caller: Origin,
        access_spec: CrossOriginStorageAccessSpec,
        staging_result: StagingWriterResult,
        callback: Box<dyn FnOnce(CrossOriginStorageStatus)>,
    ) {
        let backend = Rc::clone(&self.backend);
        let ui = Rc::clone(&self.ui_queue);
        self.backend_queue.post(move || {
            let status = match backend.borrow_mut().as_mut() {
                Some(backend) => backend.commit(hash, caller, access_spec, staging_result),
                None => CrossOriginStorageStatus::OperationFailed,
            };
            ui.post(move || callback(status));
        });
    }

    /// `CreateStagingWriter(algorithm, callback)`. The writer is `None` on
    /// failure, as the null `SequenceBound` of the C++.
    pub fn create_staging_writer(
        &self,
        algorithm: CrossOriginStorageAlgorithm,
        callback: CreateStagingWriterCallback,
    ) {
        let backend = Rc::clone(&self.backend);
        let ui = Rc::clone(&self.ui_queue);
        self.backend_queue.post(move || {
            let writer = match backend.borrow_mut().as_mut() {
                Some(backend) => backend.create_staging_writer(algorithm),
                None => None,
            };
            ui.post(move || callback(writer));
        });
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<CrossOriginStorageRegistry> {
        self.weak_self.clone()
    }

    /// `SynchronouslyResetBackendForTesting()`: runs the pending backend tasks,
    /// then destroys the backend. Later operations report failure.
    pub fn synchronously_reset_backend_for_testing(&self) {
        self.backend_queue.run_until_idle();
        let backend = self.backend.borrow_mut().take();
        drop(backend);
    }
}
