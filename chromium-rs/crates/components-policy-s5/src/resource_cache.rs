// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/cloud/resource_cache.{h,cc}`.
//!
//! A cache of resources on disk, organized as a directory per key with one
//! file per subkey. Key and subkey names are base64url-encoded (with padding)
//! to become file names. Every operation is synchronous: the C++ runs them on
//! a sequenced task runner, and the constructor's initial size computation is
//! run here directly instead of being posted.
//!
//! # Panics
//!
//! The C++ `NOTREACHED()` calls for an empty key or subkey are panics here.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};

/// `Base64UrlEncode(const std::set<std::string>&, ...)`: encodes every name.
///
/// # Panics
///
/// Panics on an empty name (`NOTREACHED` in C++).
fn encode_names(input: &BTreeSet<Vec<u8>>) -> BTreeSet<String> {
    input
        .iter()
        .map(|plain| {
            assert!(!plain.is_empty(), "empty name");
            base64url_encode(plain, true)
        })
        .collect()
}

/// `base::IsLink`: whether `path` is a symbolic link. Errors count as no link.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// The name of `path` as text, or an empty string if it is not ASCII.
/// `FilePath::BaseName().MaybeAsASCII()`.
fn ascii_base_name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
}

/// Lists the entries of `dir` that are files (`want_files`) or directories
/// (`want_dirs`), without following symbolic links. Non-recursive.
/// `base::FileEnumerator` with `FILES` or `DIRECTORIES`.
fn enumerate(dir: &Path, want_files: bool, want_dirs: bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            let is_dir = fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir());
            if is_dir {
                want_dirs
            } else {
                want_files
            }
        })
        .collect()
}

/// `ResourceCache`.
#[derive(Debug)]
pub struct ResourceCache {
    /// The cache directory.
    cache_dir: PathBuf,
    /// Maximum size of the cache directory, if limited.
    max_cache_size: Option<i64>,
    /// The size of the cache directory. Only kept if `max_cache_size` is set.
    current_cache_size: i64,
}

impl ResourceCache {
    /// Creates a cache in `cache_dir`, limited to `max_cache_size` bytes if
    /// given.
    pub fn new(cache_dir: PathBuf, max_cache_size: Option<i64>) -> Self {
        let mut cache = Self {
            cache_dir,
            max_cache_size,
            current_cache_size: 0,
        };
        // `InitCurrentCacheSize` is posted to the task runner in the C++.
        if cache.max_cache_size.is_some() {
            cache.current_cache_size = cache.cache_dir_or_file_size(&cache.cache_dir.clone());
        }
        cache
    }

    /// Stores `data` under (`key`, `subkey`). Returns the file path if the
    /// store succeeded, and `None` otherwise.
    pub fn store(&mut self, key: &[u8], subkey: &[u8], data: &[u8]) -> Option<PathBuf> {
        let subkey_path = self.verify_key_path_and_get_subkey_path(key, true, subkey)?;
        let size = i64::try_from(data.len()).unwrap_or(i64::MAX);
        if let Some(max) = self.max_cache_size {
            let existing = self.cache_dir_or_file_size(&subkey_path);
            if self
                .current_cache_size
                .saturating_sub(existing)
                .saturating_add(size)
                > max
            {
                // Data doesn't fit in the cache.
                return None;
            }
        }
        if !self.write_cache_file(&subkey_path, data) {
            return None;
        }
        Some(subkey_path)
    }

    /// Loads the contents of (`key`, `subkey`) into `data`. Returns the file
    /// path if it could be read, and `None` if (`key`, `subkey`) is not found,
    /// is a symbolic link, or cannot be read.
    pub fn load(&mut self, key: &[u8], subkey: &[u8], data: &mut Vec<u8>) -> Option<PathBuf> {
        // Only read from `subkey_path` if it is not a symlink.
        let subkey_path = self.verify_key_path_and_get_subkey_path(key, false, subkey)?;
        if is_link(&subkey_path) {
            return None;
        }
        data.clear();
        match fs::read(&subkey_path) {
            Ok(contents) => {
                *data = contents;
                Some(subkey_path)
            }
            Err(_) => None,
        }
    }

    /// Loads all the subkeys of `key` into `contents`, keyed by the decoded
    /// subkey.
    pub fn load_all_subkeys(&self, key: &[u8], contents: &mut BTreeMap<Vec<u8>, Vec<u8>>) {
        contents.clear();
        let Some(key_path) = self.verify_key_path(key, false) else {
            return;
        };
        for path in enumerate(&key_path, true, false) {
            let encoded_subkey = ascii_base_name(&path);
            // Only read if it is not a symlink and its name is a base64 string.
            if is_link(&path) {
                continue;
            }
            let Some(subkey) =
                base64url_decode(encoded_subkey, Base64UrlDecodePolicy::RequirePadding)
            else {
                continue;
            };
            if subkey.is_empty() {
                continue;
            }
            if let Ok(data) = fs::read(&path) {
                contents.insert(subkey, data);
            }
        }
    }

    /// Deletes (`key`, `subkey`), and the directory of `key` if it is empty.
    pub fn delete(&mut self, key: &[u8], subkey: &[u8]) {
        if let Some(subkey_path) = self.verify_key_path_and_get_subkey_path(key, false, subkey) {
            self.delete_cache_file(&subkey_path, false);
        }
        // `DeleteCacheFile` does nothing if the directory is not empty.
        if let Some(key_path) = self.verify_key_path(key, false) {
            self.delete_cache_file(&key_path, false);
        }
    }

    /// Deletes all the subkeys of `key`.
    pub fn clear(&mut self, key: &[u8]) {
        if let Some(key_path) = self.verify_key_path(key, false) {
            self.delete_cache_file(&key_path, true);
        }
    }

    /// Deletes the subkeys of `key` for which `filter` returns true. Subkeys
    /// with a name that does not decode are deleted too. The directory of `key`
    /// is deleted if it is then empty.
    pub fn filter_subkeys(&mut self, key: &[u8], filter: &dyn Fn(&[u8]) -> bool) {
        let Some(key_path) = self.verify_key_path(key, false) else {
            return;
        };
        for subkey_path in enumerate(&key_path, true, false) {
            let decoded = base64url_decode(
                ascii_base_name(&subkey_path),
                Base64UrlDecodePolicy::RequirePadding,
            );
            // Delete files with invalid names, and files whose subkey passes the
            // filter.
            let delete = match decoded {
                None => true,
                Some(subkey) => subkey.is_empty() || filter(&subkey),
            };
            if delete {
                self.delete_cache_file(&subkey_path, true);
            }
        }
        // `Delete()` does nothing if the directory is not empty.
        self.delete_cache_file(&key_path, false);
    }

    /// Deletes all keys not in `keys_to_keep`, along with their subkeys.
    pub fn purge_other_keys(&mut self, keys_to_keep: &BTreeSet<Vec<u8>>) {
        let encoded_keys_to_keep = encode_names(keys_to_keep);
        for path in enumerate(&self.cache_dir.clone(), false, true) {
            let name = ascii_base_name(&path);
            if !encoded_keys_to_keep.contains(name) {
                self.delete_cache_file(&path, true);
            }
        }
    }

    /// Deletes all the subkeys of `key` not in `subkeys_to_keep`, and the
    /// directory of `key` if it is then empty.
    pub fn purge_other_subkeys(&mut self, key: &[u8], subkeys_to_keep: &BTreeSet<Vec<u8>>) {
        let Some(key_path) = self.verify_key_path(key, false) else {
            return;
        };
        let encoded_subkeys_to_keep = encode_names(subkeys_to_keep);
        for path in enumerate(&key_path, true, false) {
            let name = ascii_base_name(&path);
            if !encoded_subkeys_to_keep.contains(name) {
                self.delete_cache_file(&path, false);
            }
        }
        // `Delete()` does nothing if the directory is not empty.
        self.delete_cache_file(&key_path, false);
    }

    /// Points at the cache directory for `key`. Returns it if it exists, or
    /// creates it when `allow_create` is set.
    fn verify_key_path(&self, key: &[u8], allow_create: bool) -> Option<PathBuf> {
        assert!(!key.is_empty(), "empty key");
        let path = self.cache_dir.join(base64url_encode(key, true));
        if allow_create {
            // `CreateDirectory` creates the missing parents too.
            fs::create_dir_all(&path).ok()?;
            Some(path)
        } else if path.is_dir() {
            Some(path)
        } else {
            None
        }
    }

    /// Points at the file of (`key`, `subkey`). Returns its path if the
    /// directory of `key` exists, or is created when `allow_create_key` is set.
    fn verify_key_path_and_get_subkey_path(
        &self,
        key: &[u8],
        allow_create_key: bool,
        subkey: &[u8],
    ) -> Option<PathBuf> {
        assert!(!subkey.is_empty(), "empty subkey");
        let key_path = self.verify_key_path(key, allow_create_key)?;
        Some(key_path.join(base64url_encode(subkey, true)))
    }

    /// Writes `data` into the file at `path` in the cache directory. Deletes
    /// the file first, so that the write does not follow a symlink.
    fn write_cache_file(&mut self, path: &Path, data: &[u8]) -> bool {
        debug_assert!(self.is_in_cache_dir(path));
        if !self.delete_cache_file(path, false) {
            return false;
        }
        if fs::write(path, data).is_ok() {
            if self.max_cache_size.is_some() {
                self.current_cache_size = self
                    .current_cache_size
                    .saturating_add(i64::try_from(data.len()).unwrap_or(i64::MAX));
            }
            return true;
        }
        // If the entire file was not written, remove it.
        self.delete_cache_file(path, false);
        false
    }

    /// Deletes `path` in the cache directory, recursively if asked, and updates
    /// the size of the cache.
    fn delete_cache_file(&mut self, path: &Path, recursive: bool) -> bool {
        debug_assert!(self.is_in_cache_dir(path));
        let size = self.cache_dir_or_file_size(path);
        let success = remove_path(path, recursive).is_ok();
        if success && self.max_cache_size.is_some() {
            self.current_cache_size = self.current_cache_size.saturating_sub(size);
        }
        success
    }

    /// The size of the directory or file `path`, skipping symbolic links. 0 if
    /// there is an error.
    fn cache_dir_or_file_size(&self, path: &Path) -> i64 {
        if is_link(path) {
            // A symlink in the cache directory counts as empty.
            return 0;
        }
        if path.is_dir() {
            return enumerate(path, true, true)
                .iter()
                .map(|child| self.cache_dir_or_file_size(child))
                .fold(0i64, i64::saturating_add);
        }
        match fs::metadata(path) {
            Ok(meta) => i64::try_from(meta.len()).unwrap_or(i64::MAX),
            Err(_) => 0,
        }
    }

    /// Whether `path` is inside the cache directory (`IsParent` in C++).
    fn is_in_cache_dir(&self, path: &Path) -> bool {
        path.starts_with(&self.cache_dir) && path != self.cache_dir
    }
}

/// `base::DeleteFile` (`recursive` false) and `base::DeletePathRecursively`.
/// Symbolic links are removed themselves, never followed. A directory that is
/// not recursive is removed only if it is empty. A path that does not exist
/// counts as removed.
fn remove_path(path: &Path, recursive: bool) -> io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
        if recursive {
            fs::remove_dir_all(path)
        } else {
            fs::remove_dir(path)
        }
    } else {
        fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests;
