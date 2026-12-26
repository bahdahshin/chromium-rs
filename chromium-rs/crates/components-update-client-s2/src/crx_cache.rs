// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/crx_cache.{h,cc}`.
//!
//! The C++ runs the cache on a `base::SequenceBound` of its own sequence. Here
//! each operation runs at the time of the call, on the calling thread, in the
//! order of the calls. Its callback is posted to the [`TaskQueue`] that the
//! cache was made with, as `base::OnceCallback::Then` posts it to the calling
//! sequence. So a callback never runs inside the call that started it.

use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, JsonOptions, Value};
use components_prefs_s1::important_file_writer::{
    restore_missing_file_if_needed, write_file_atomically,
};
use components_update_client_s1::update_client_errors::UnpackerError;
use components_zucchini_s2::utils::{
    delete_empty_directory, delete_file, delete_file_and_empty_parent_directory,
    retry_file_operation, verify_file_hash256, RETRY_FILE_OPERATION_SLEEP,
    RETRY_FILE_OPERATION_TRIES,
};
use crypto_s1::hash::SHA256_SIZE;
use crypto_s1::primitives::Primitives;

/// The metadata file of the cache, `kMetadataFileName`.
const METADATA_FILE_NAME: &str = "metadata.json";

/// The app ID and hash pairs of the cache, sorted by app ID. This is the
/// `std::multimap<std::string, std::string>` of the C++. Hashes with the same
/// app ID keep the order of the metadata, which is sorted by hash.
pub type HashesByAppId = Vec<(String, String)>;

/// `CrxCacheSynchronous`: the operations that may block, in the cache's own
/// sequence.
trait CrxCacheSynchronous {
    fn list_hashes_by_app_id(&self) -> HashesByAppId;
    fn get_by_hash(&self, hash: &str) -> Result<PathBuf, UnpackerError>;
    fn put(&mut self, file: &Path, app_id: &str, hash: &str) -> Result<PathBuf, UnpackerError>;
    fn remove_all(&mut self, app_id: &str);
    fn discard(&mut self, file: &Path);
    fn remove_if_not(&mut self, app_ids: &[String]);
}

/// A filesystem-backed cache of CRX files. See `crx_cache.h`.
///
/// The cache keeps its files in `cache_root`, and the metadata of the entries
/// in `cache_root/metadata.json`. It keeps only one file per app ID.
pub struct CrxCache {
    delegate: RefCell<Box<dyn CrxCacheSynchronous>>,
    task_queue: TaskQueue,
}

impl CrxCache {
    /// Makes a cache in `cache_root`, and deletes any content of `cache_root`
    /// that does not belong to the cache. If `cache_root` is `None`,
    /// [`CrxCache::get_by_hash`] and [`CrxCache::put`] return
    /// `CrxCacheNotProvided`, while [`CrxCache::discard`] still deletes external
    /// files. `primitives` computes the SHA-256 hashes of the files that
    /// [`CrxCache::discard`] checks. Callbacks run on `task_queue`.
    pub fn new(
        cache_root: Option<PathBuf>,
        primitives: Rc<dyn Primitives>,
        task_queue: TaskQueue,
    ) -> Self {
        let delegate: Box<dyn CrxCacheSynchronous> = match cache_root {
            Some(path) => Box::new(CrxCacheImpl::new(path, primitives)),
            None => Box::new(CrxCacheError),
        };
        Self {
            delegate: RefCell::new(delegate),
            task_queue,
        }
    }

    /// Passes the app ID and hash pairs that are in the cache to `callback`.
    pub fn list_hashes_by_app_id(&self, callback: impl FnOnce(HashesByAppId) + 'static) {
        let hashes = self.delegate.borrow().list_hashes_by_app_id();
        self.task_queue.post(move || callback(hashes));
    }

    /// Passes the cached file with `hash` to `callback`. If there is no such
    /// file, the error is `CrxCacheFileNotCached`.
    pub fn get_by_hash(
        &self,
        hash: &str,
        callback: impl FnOnce(Result<PathBuf, UnpackerError>) + 'static,
    ) {
        let result = self.delegate.borrow().get_by_hash(hash);
        self.task_queue.post(move || callback(result));
    }

    /// Adds `file` to the cache, evicting the entries with the same `app_id`
    /// first. The file is moved into the cache, and its parent directory is
    /// deleted if it is empty. `callback` gets the new path of the file.
    pub fn put(
        &self,
        file: &Path,
        app_id: &str,
        hash: &str,
        callback: impl FnOnce(Result<PathBuf, UnpackerError>) + 'static,
    ) {
        let result = self.delegate.borrow_mut().put(file, app_id, hash);
        self.task_queue.post(move || callback(result));
    }

    /// Removes all the entries with `app_id`, then runs `callback`.
    pub fn remove_all(&self, app_id: &str, callback: impl FnOnce() + 'static) {
        self.delegate.borrow_mut().remove_all(app_id);
        self.task_queue.post(callback);
    }

    /// Deletes `file` unless the cache owns it, then runs `callback`. See
    /// `crx_cache.h` for the cases.
    pub fn discard(&self, file: &Path, callback: impl FnOnce() + 'static) {
        self.delegate.borrow_mut().discard(file);
        self.task_queue.post(callback);
    }

    /// Removes all the entries that are not associated with any of `app_ids`,
    /// then runs `callback`.
    pub fn remove_if_not(&self, app_ids: &[String], callback: impl FnOnce() + 'static) {
        self.delegate.borrow_mut().remove_if_not(app_ids);
        self.task_queue.post(callback);
    }

    /// Waits for the queued operations. `synchronous_done_callback` runs at
    /// once, and `reply_callback` is posted to the task queue.
    pub fn flush(
        &self,
        reply_callback: Option<Box<dyn FnOnce()>>,
        synchronous_done_callback: Option<Box<dyn FnOnce()>>,
    ) {
        if let Some(done) = synchronous_done_callback {
            done();
        }
        if let Some(reply) = reply_callback {
            self.task_queue.post(reply);
        }
    }
}

/// `DeleteExternalFile`. Skips empty or relative paths, paths containing `..`,
/// paths ending with a separator and directories. Otherwise deletes the file
/// and its parent directory if it is empty.
fn delete_external_file(file: &Path) {
    if !file.is_absolute() || references_parent(file) || ends_with_separator(file) || file.is_dir()
    {
        return;
    }
    // The C++ logs an error if this fails. The result is not used.
    delete_file_and_empty_parent_directory(file);
}

/// `FilePath::ReferencesParent`: true if a component is `..`.
fn references_parent(path: &Path) -> bool {
    path.components()
        .any(|component| component == Component::ParentDir)
}

/// `FilePath::EndsWithSeparator`: true if the last byte is `/`.
fn ends_with_separator(path: &Path) -> bool {
    path.as_os_str().as_bytes().last() == Some(&b'/')
}

/// The `hashes` dictionary of the metadata. The constructor makes sure that it
/// is always there, so it is `None` only if the metadata is changed elsewhere.
fn hashes_of(metadata: &Dict) -> Option<&Dict> {
    metadata.get("hashes").and_then(Value::as_dict)
}

fn hashes_mut(metadata: &mut Dict) -> Option<&mut Dict> {
    metadata.get_mut("hashes").and_then(Value::as_dict_mut)
}

/// `FindString("appid")` of an entry of the `hashes` dictionary.
fn app_id_of(entry: &Value) -> Option<&str> {
    entry.as_dict()?.get("appid")?.as_str()
}

/// The cache that works on a directory. See `CrxCacheImpl` in `crx_cache.cc`.
///
/// The metadata file has this format:
///
/// ```text
/// { "hashes": { "hash1": {"appid": "appid1"}, "hash2": {"appid": "appid1"} } }
/// ```
///
/// and the files are at `cache_root/hash1`, `cache_root/hash2` and so on.
struct CrxCacheImpl {
    cache_root: PathBuf,
    metadata_path: PathBuf,
    primitives: Rc<dyn Primitives>,
    metadata: Dict,
}

impl CrxCacheImpl {
    fn new(cache_root: PathBuf, primitives: Rc<dyn Primitives>) -> Self {
        // The C++ ignores the result of CreateDirectory.
        let _ = fs::create_dir_all(&cache_root);
        let metadata_path = cache_root.join(METADATA_FILE_NAME);
        restore_missing_file_if_needed(&metadata_path);

        let mut metadata = Dict::new();
        let mut dirty = false;
        match fs::read(&metadata_path) {
            Ok(bytes) => {
                let parsed = std::str::from_utf8(&bytes)
                    .ok()
                    .and_then(|json| Value::from_json_with(json, JsonOptions::default()));
                match parsed {
                    Some(Value::Dict(dict)) => metadata = dict,
                    _ => dirty = true,
                }
                if hashes_of(&metadata).is_none() {
                    metadata.insert("hashes".to_string(), Value::Dict(Dict::new()));
                    dirty = true;
                }
            }
            Err(_) => {
                metadata.insert("hashes".to_string(), Value::Dict(Dict::new()));
            }
        }

        let mut expected_hashes: HashSet<String> = hashes_of(&metadata)
            .map(|hashes| hashes.keys().cloned().collect())
            .unwrap_or_default();
        let mut found_hashes: HashSet<String> = HashSet::new();

        // Remove the files that have no metadata entry.
        if let Ok(entries) = fs::read_dir(&cache_root) {
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|file_type| file_type.is_dir()) {
                    continue;
                }
                let path = entry.path();
                // A name that is not valid UTF-8 cannot be a hash, so it has no
                // entry and is deleted, as in C++. It is not converted with a
                // lossy conversion, which could match a key by accident.
                let basename = entry.file_name().to_str().map(str::to_string);
                if basename.as_deref() == Some(METADATA_FILE_NAME) {
                    continue;
                }
                if let Some(basename) = basename.filter(|name| expected_hashes.contains(name)) {
                    found_hashes.insert(basename);
                } else {
                    retry_file_operation(
                        &mut delete_file,
                        &path,
                        RETRY_FILE_OPERATION_TRIES,
                        RETRY_FILE_OPERATION_SLEEP,
                    );
                }
            }
        }

        // Remove the metadata entries whose files are missing.
        let missing: Vec<String> = expected_hashes
            .drain()
            .filter(|hash| !found_hashes.contains(hash))
            .collect();
        if !missing.is_empty() {
            if let Some(hashes) = hashes_mut(&mut metadata) {
                for hash in &missing {
                    hashes.remove(hash);
                }
            }
            dirty = true;
        }

        let cache = Self {
            cache_root,
            metadata_path,
            primitives,
            metadata,
        };
        if dirty {
            cache.persist_metadata();
        }
        cache
    }

    /// `PersistMetadata`: writes `metadata.json` through a temporary file.
    fn persist_metadata(&self) {
        let json = Value::Dict(self.metadata.clone()).to_json();
        // ImportantFileWriter logs the error of a failed write, and goes on.
        write_file_atomically(&self.metadata_path, json.as_bytes());
    }

    /// `Remove`: deletes the file of `hash` and its entry in the metadata.
    fn remove(&mut self, hash: &str) {
        retry_file_operation(
            &mut delete_file,
            &self.cache_root.join(hash),
            RETRY_FILE_OPERATION_TRIES,
            RETRY_FILE_OPERATION_SLEEP,
        );
        if let Some(hashes) = hashes_mut(&mut self.metadata) {
            hashes.remove(hash);
        }
    }

    /// `RemoveAllInternal`: removes the entries with `app_id` and returns true
    /// if there were any. It does not persist the metadata.
    fn remove_all_internal(&mut self, app_id: &str) -> bool {
        let eviction_hashes: Vec<String> = hashes_of(&self.metadata)
            .map(|hashes| {
                hashes
                    .iter()
                    .filter(|(_, value)| app_id_of(value) == Some(app_id))
                    .map(|(hash, _)| hash.clone())
                    .collect()
            })
            .unwrap_or_default();
        for hash in &eviction_hashes {
            self.remove(hash);
        }
        !eviction_hashes.is_empty()
    }
}

impl CrxCacheSynchronous for CrxCacheImpl {
    fn list_hashes_by_app_id(&self) -> HashesByAppId {
        let mut hashes = HashesByAppId::new();
        if let Some(dict) = hashes_of(&self.metadata) {
            for (hash, value) in dict {
                if let Some(item_app_id) = app_id_of(value) {
                    hashes.push((item_app_id.to_string(), hash.clone()));
                }
            }
        }
        // A stable sort keeps the hashes of one app ID in the order of the
        // metadata, as a multimap does.
        hashes.sort_by(|a, b| a.0.cmp(&b.0));
        hashes
    }

    fn get_by_hash(&self, hash: &str) -> Result<PathBuf, UnpackerError> {
        let Some(hashes) = hashes_of(&self.metadata) else {
            return Err(UnpackerError::CrxCacheMetadataCorrupted);
        };
        if !hashes.contains_key(hash) {
            return Err(UnpackerError::CrxCacheFileNotCached);
        }
        Ok(self.cache_root.join(hash))
    }

    fn put(&mut self, file: &Path, app_id: &str, hash: &str) -> Result<PathBuf, UnpackerError> {
        let dest = self.cache_root.join(hash);
        if file == dest {
            return Ok(dest); // Already cached.
        }

        // The entries of the app are evicted first, and the metadata is
        // persisted on every path that returns from here, as in C++.
        let mut dirty = self.remove_all_internal(app_id);
        let result = self.put_inner(file, &dest, app_id, hash, &mut dirty);
        if dirty {
            self.persist_metadata();
        }
        result
    }

    fn remove_all(&mut self, app_id: &str) {
        if self.remove_all_internal(app_id) {
            self.persist_metadata();
        }
    }

    fn discard(&mut self, file: &Path) {
        if !file.is_absolute() || references_parent(file) || ends_with_separator(file) {
            return;
        }
        let dir_name = file.parent().unwrap_or_else(|| Path::new(""));
        if dir_name == self.cache_root {
            // A file in the cache directory: its name is its hash. It is only
            // evicted if its contents do not match.
            let name = file
                .file_name()
                .map(|name| name.as_bytes())
                .unwrap_or_default();
            let is_valid_hash =
                name.len() == SHA256_SIZE * 2 && name.iter().all(u8::is_ascii_hexdigit);
            if is_valid_hash {
                if let Ok(hash) = std::str::from_utf8(name) {
                    let in_metadata =
                        hashes_of(&self.metadata).is_some_and(|hashes| hashes.contains_key(hash));
                    if in_metadata && !verify_file_hash256(self.primitives.as_ref(), file, hash) {
                        let hash = hash.to_string();
                        self.remove(&hash);
                        self.persist_metadata();
                    }
                }
            }
            return;
        }
        if file == self.cache_root || file.starts_with(&self.cache_root) {
            return;
        }
        delete_external_file(file);
    }

    fn remove_if_not(&mut self, app_ids: &[String]) {
        let retained_ids: HashSet<&str> = app_ids.iter().map(String::as_str).collect();
        let mut removed = false;
        for (id, _) in self.list_hashes_by_app_id() {
            if !retained_ids.contains(id.as_str()) {
                removed |= self.remove_all_internal(&id);
            }
        }
        if removed {
            self.persist_metadata();
        }
    }
}

impl CrxCacheImpl {
    /// The part of `Put` after the eviction. `dirty` is set when the metadata
    /// changes.
    fn put_inner(
        &mut self,
        file: &Path,
        dest: &Path,
        app_id: &str,
        hash: &str,
        dirty: &mut bool,
    ) -> Result<PathBuf, UnpackerError> {
        if fs::create_dir_all(&self.cache_root).is_err() {
            return Err(UnpackerError::FailedToCreateCacheDir);
        }
        if fs::rename(file, dest).is_err() {
            return Err(UnpackerError::FailedToAddToCache);
        }
        // The C++ logs an error if the directory is not empty, and goes on.
        delete_empty_directory(file.parent().unwrap_or_else(|| Path::new("")));

        // Update the metadata. The `hashes` dictionary is always there.
        let mut data = Dict::new();
        data.insert("appid".to_string(), Value::String(app_id.to_string()));
        if let Some(hashes) = hashes_mut(&mut self.metadata) {
            hashes.insert(hash.to_string(), Value::Dict(data));
        }
        *dirty = true;
        Ok(dest.to_path_buf())
    }
}

/// `CrxCacheError`: the cache when no directory is given.
struct CrxCacheError;

impl CrxCacheSynchronous for CrxCacheError {
    fn list_hashes_by_app_id(&self) -> HashesByAppId {
        HashesByAppId::new()
    }

    fn get_by_hash(&self, _hash: &str) -> Result<PathBuf, UnpackerError> {
        Err(UnpackerError::CrxCacheNotProvided)
    }

    fn put(&mut self, _file: &Path, _app_id: &str, _hash: &str) -> Result<PathBuf, UnpackerError> {
        Err(UnpackerError::CrxCacheNotProvided)
    }

    fn remove_all(&mut self, _app_id: &str) {}

    fn discard(&mut self, file: &Path) {
        delete_external_file(file);
    }

    fn remove_if_not(&mut self, _app_ids: &[String]) {}
}

#[cfg(test)]
mod tests;
