// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `storage::StorageDirectory`: the WebStorage directory of a profile, where
//! the storage buckets are kept. Port of
//! `storage/browser/quota/storage_directory.{h,cc}`.
//!
//! Directories are "doomed" by renaming them to a name that contains
//! `-doomed-`, and the doomed entries are deleted later by `clear_doomed` and
//! `clear_doomed_buckets`. A symlink is renamed and deleted as a link, so its
//! target is never touched.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use components_services_s1::storage::buckets::bucket_locator::BucketLocator;
use components_services_s3::storage_constants::WEB_STORAGE_DIRECTORY;

use crate::storage_directory_util::create_bucket_path;

/// The part of a doomed name that is between the name and the random suffix.
const DOOMED_PATH_NAME: &str = "-doomed-";

/// Returns true if the path exists, following symlinks, as `base::PathExists`
/// does.
fn path_exists(path: &Path) -> bool {
    path.exists()
}

/// Returns true if `path` is a symbolic link, as `base::IsLink` does.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// Deletes `path`, and everything in it if it is a directory. A symbolic link
/// is removed as a link, and its target is not touched. Returns false on
/// failure, as `base::DeletePathRecursively` does.
fn delete_path_recursively(path: &Path) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    if metadata.file_type().is_dir() {
        fs::remove_dir_all(path).is_ok()
    } else {
        fs::remove_file(path).is_ok()
    }
}

/// Returns a counter-based suffix for a doomed name. Each call gives a new
/// value in this process, and the process id and the time keep names apart
/// from those of other processes.
fn next_doomed_suffix() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    format!("{:x}-{:x}-{:x}", std::process::id(), count, nanos)
}

/// Returns a name for `path` that does not exist yet, and that contains
/// `-doomed-`. The name is in the same folder as `path`.
fn doomed_path_for(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let base_name = path.file_name().unwrap_or_default();
    loop {
        let mut name = OsString::from(base_name);
        name.push(DOOMED_PATH_NAME);
        name.push(next_doomed_suffix());
        let candidate = parent.join(name);
        if fs::symlink_metadata(&candidate).is_err() {
            return candidate;
        }
    }
}

/// Returns the entries of `dir` whose names contain `-doomed-` and start with
/// `prefix`.
fn enumerate_doomed(dir: &Path, prefix: &str) -> BTreeSet<PathBuf> {
    let mut paths = BTreeSet::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return paths;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with(prefix) && name.contains(DOOMED_PATH_NAME) {
            paths.insert(dir.join(name));
        }
    }
    paths
}

/// Interface for handling the WebStorage directory for a profile where
/// Storage Buckets data is stored.
#[derive(Debug)]
pub struct StorageDirectory {
    /// The path where WebStorage data is persisted to disk.
    web_storage_path: PathBuf,
}

impl StorageDirectory {
    /// Creates the interface for the WebStorage directory of `profile_path`.
    ///
    /// # Panics
    ///
    /// Panics if `profile_path` is empty, which is the incognito profile.
    pub fn new(profile_path: &Path) -> Self {
        assert!(
            !profile_path.as_os_str().is_empty(),
            "Should not be called in incognito mode."
        );
        Self {
            web_storage_path: profile_path.join(WEB_STORAGE_DIRECTORY),
        }
    }

    /// Creates the storage directory. Returns true if the creation succeeds or
    /// the directory already exists.
    pub fn create(&self) -> bool {
        fs::create_dir_all(&self.web_storage_path).is_ok()
    }

    /// Marks the current storage directory for deletion. Returns true on
    /// success.
    pub fn doom(&self) -> bool {
        doom_path(&self.web_storage_path)
    }

    /// Deletes the doomed storage directories.
    pub fn clear_doomed(&self) {
        for path in self.enumerate_doomed_directories() {
            let _ = delete_path_recursively(&path);
        }
    }

    /// Creates the storage directory for `bucket` under `web_storage_path`.
    /// Returns true if the creation succeeds or the directory already exists.
    pub fn create_bucket(&self, bucket: &BucketLocator) -> bool {
        let bucket_path = create_bucket_path(self.profile_path(), bucket);
        fs::create_dir_all(bucket_path).is_ok()
    }

    /// Finds the storage directory for `bucket` and marks it for deletion.
    /// Returns true on success.
    pub fn doom_bucket(&self, bucket: &BucketLocator) -> bool {
        let bucket_path = create_bucket_path(self.profile_path(), bucket);
        doom_path(&bucket_path)
    }

    /// Deletes the doomed bucket directories found under `web_storage_path`.
    pub fn clear_doomed_buckets(&self) {
        for path in self.enumerate_doomed_buckets() {
            let _ = delete_path_recursively(&path);
        }
    }

    /// The path where WebStorage data is persisted to disk.
    pub fn path(&self) -> &Path {
        &self.web_storage_path
    }

    /// The doomed directories of the profile, for tests.
    pub fn enumerate_doomed_directories_for_testing(&self) -> BTreeSet<PathBuf> {
        self.enumerate_doomed_directories()
    }

    /// The doomed buckets, for tests.
    pub fn enumerate_doomed_buckets_for_testing(&self) -> BTreeSet<PathBuf> {
        self.enumerate_doomed_buckets()
    }

    /// The folder that holds the WebStorage directory, which is the profile
    /// folder.
    fn profile_path(&self) -> &Path {
        self.web_storage_path
            .parent()
            .unwrap_or_else(|| Path::new(""))
    }

    fn enumerate_doomed_directories(&self) -> BTreeSet<PathBuf> {
        let prefix = format!("{WEB_STORAGE_DIRECTORY}{DOOMED_PATH_NAME}");
        enumerate_doomed(self.profile_path(), &prefix)
    }

    fn enumerate_doomed_buckets(&self) -> BTreeSet<PathBuf> {
        enumerate_doomed(&self.web_storage_path, "")
    }
}

/// Marks `path` for deletion by renaming it to a doomed name. Returns true if
/// nothing is there, or if the rename succeeds.
fn doom_path(path: &Path) -> bool {
    if !path_exists(path) && !is_link(path) {
        return true;
    }
    // Rename `path` onto a name that does not exist yet. `rename` does not copy
    // the target of a symlink, so a planted link is moved as a link.
    let doomed_dir = doomed_path_for(path);
    fs::rename(path, doomed_dir).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_services_s1::storage::buckets::bucket_id::BucketId;
    use storage_browser_s1::storage_key::create_from_string_for_testing;

    use crate::storage_directory_util::create_client_bucket_path;
    use sql_s1::quota_client_type::QuotaClientType;

    /// A temporary folder that is deleted when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let count = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "storage-directory-test-{}-{count}-{nanos}",
                std::process::id()
            ));
            assert!(fs::create_dir_all(&path).is_ok());
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn bucket(id: u64) -> BucketLocator {
        BucketLocator::new(
            BucketId::from_unsafe_value(id),
            create_from_string_for_testing("http://example/"),
            false,
        )
    }

    /// Returns the fixture: the temporary folder, which outlives the storage
    /// directory, and the storage directory of its profile.
    fn fixture() -> (TempDir, StorageDirectory) {
        let temp = TempDir::new();
        let storage = StorageDirectory::new(temp.path());
        (temp, storage)
    }

    #[test]
    fn create_directory() {
        let (_temp, storage) = fixture();
        let storage_path = storage.path().to_path_buf();
        assert!(!path_exists(&storage_path));
        assert!(storage.create());
        assert!(path_exists(&storage_path));
        // Should still return true if it already exists.
        assert!(storage.create());
        assert!(path_exists(&storage_path));
    }

    #[test]
    fn doom_and_clear_storage() {
        let (_temp, storage) = fixture();
        let storage_path = storage.path().to_path_buf();
        assert!(storage.create());
        assert!(path_exists(&storage_path));

        // Write data into the directory.
        assert!(fs::write(storage_path.join("FakeStorage"), "dummy_content").is_ok());
        assert!(storage.doom());
        assert!(!path_exists(&storage_path));

        let directories = storage.enumerate_doomed_directories_for_testing();
        assert_eq!(directories.len(), 1);
        storage.clear_doomed();
        let directories = storage.enumerate_doomed_directories_for_testing();
        assert_eq!(directories.len(), 0);
    }

    #[test]
    fn clear_doomed_multiple() {
        let (_temp, storage) = fixture();
        // Create and doom the storage directory multiple times.
        for _ in 0..5 {
            assert!(storage.create());
            assert!(storage.doom());
        }
        let directories = storage.enumerate_doomed_directories_for_testing();
        assert_eq!(directories.len(), 5);
        storage.clear_doomed();
        let directories = storage.enumerate_doomed_directories_for_testing();
        assert_eq!(directories.len(), 0);
    }

    #[test]
    fn create_bucket_directory() {
        let (temp, storage) = fixture();
        let example_bucket = bucket(123);
        let bucket_path = create_bucket_path(temp.path(), &example_bucket);
        assert!(!path_exists(&bucket_path));
        assert!(storage.create_bucket(&example_bucket));
        assert!(path_exists(&bucket_path));
        // Should still return true if it already exists.
        assert!(storage.create_bucket(&example_bucket));
        assert!(path_exists(&bucket_path));
    }

    #[test]
    fn doom_and_clear_bucket_directory() {
        let (temp, storage) = fixture();
        let bucket1 = bucket(1);
        let bucket2 = bucket(2);

        // Create the directories for the buckets.
        assert!(storage.create_bucket(&bucket1));
        assert!(storage.create_bucket(&bucket2));

        // Write data into the bucket directories.
        let bucket1_idb_path =
            create_client_bucket_path(temp.path(), &bucket1, QuotaClientType::IndexedDatabase);
        let bucket2_idb_path =
            create_client_bucket_path(temp.path(), &bucket2, QuotaClientType::IndexedDatabase);
        assert!(fs::create_dir_all(&bucket1_idb_path).is_ok());
        assert!(fs::create_dir_all(&bucket2_idb_path).is_ok());
        assert!(fs::write(bucket1_idb_path.join("FakeStorage"), "fake_content").is_ok());
        assert!(fs::write(bucket2_idb_path.join("FakeStorage"), "fake_content").is_ok());

        assert!(storage.doom_bucket(&bucket1));
        assert!(!path_exists(&bucket1_idb_path));
        assert!(path_exists(&bucket2_idb_path));

        let directories = storage.enumerate_doomed_buckets_for_testing();
        assert_eq!(directories.len(), 1);
        storage.clear_doomed_buckets();
        let directories = storage.enumerate_doomed_buckets_for_testing();
        assert_eq!(directories.len(), 0);
    }

    #[test]
    fn clear_multiple_doomed_buckets() {
        let (_temp, storage) = fixture();
        let bucket1 = bucket(1);
        let bucket2 = bucket(2);
        assert!(storage.create_bucket(&bucket1));
        assert!(storage.create_bucket(&bucket2));
        assert!(storage.doom_bucket(&bucket1));
        assert!(storage.doom_bucket(&bucket2));

        let directories = storage.enumerate_doomed_buckets_for_testing();
        assert_eq!(directories.len(), 2);
        storage.clear_doomed_buckets();
        let directories = storage.enumerate_doomed_buckets_for_testing();
        assert_eq!(directories.len(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn doom_and_clear_bucket_symlink_does_not_follow_target() {
        use std::os::unix::fs::symlink;

        let (temp, storage) = fixture();
        let external_dir = temp.path().join("external_target");
        assert!(fs::create_dir_all(&external_dir).is_ok());
        let secret_file = external_dir.join("secret.txt");
        assert!(fs::write(&secret_file, "secret_content").is_ok());

        assert!(storage.create());
        let bucket = bucket(1);
        let bucket_path = create_bucket_path(temp.path(), &bucket);
        assert!(symlink(&external_dir, &bucket_path).is_ok());

        assert!(storage.doom_bucket(&bucket));
        assert!(!path_exists(&bucket_path));
        assert!(!is_link(&bucket_path));

        let doomed_buckets = storage.enumerate_doomed_buckets_for_testing();
        assert_eq!(doomed_buckets.len(), 1);
        // The doomed entry must be the renamed symlink itself, not a copied
        // directory.
        let doomed = doomed_buckets.iter().next();
        assert!(doomed.is_some_and(|path| is_link(path)));

        storage.clear_doomed_buckets();
        assert!(storage.enumerate_doomed_buckets_for_testing().is_empty());

        // The external target directory and file must remain untouched.
        assert_eq!(
            fs::read_to_string(&secret_file).ok().as_deref(),
            Some("secret_content")
        );
    }

    #[cfg(unix)]
    #[test]
    fn doom_and_clear_bucket_file_and_broken_symlinks() {
        use std::os::unix::fs::symlink;

        let (temp, storage) = fixture();
        let external_file = temp.path().join("external_file.txt");
        assert!(fs::write(&external_file, "file_content").is_ok());
        let nonexistent_target = temp.path().join("nonexistent");

        assert!(storage.create());
        let bucket1 = bucket(1);
        let bucket2 = bucket(2);
        let bucket1_path = create_bucket_path(temp.path(), &bucket1);
        let bucket2_path = create_bucket_path(temp.path(), &bucket2);
        assert!(symlink(&external_file, &bucket1_path).is_ok());
        assert!(symlink(&nonexistent_target, &bucket2_path).is_ok());

        assert!(storage.doom_bucket(&bucket1));
        assert!(storage.doom_bucket(&bucket2));
        assert!(!is_link(&bucket1_path));
        assert!(!is_link(&bucket2_path));

        let doomed_buckets = storage.enumerate_doomed_buckets_for_testing();
        assert_eq!(doomed_buckets.len(), 2);
        storage.clear_doomed_buckets();
        assert!(storage.enumerate_doomed_buckets_for_testing().is_empty());
        assert!(path_exists(&external_file));
    }

    #[cfg(unix)]
    #[test]
    fn doom_and_clear_storage_symlink_does_not_follow_target() {
        use std::os::unix::fs::symlink;

        let (temp, storage) = fixture();
        let external_dir = temp.path().join("external_target");
        assert!(fs::create_dir_all(&external_dir).is_ok());
        let secret_file = external_dir.join("secret.txt");
        assert!(fs::write(&secret_file, "secret_content").is_ok());
        assert!(symlink(&external_dir, storage.path()).is_ok());

        assert!(storage.doom());
        assert!(!is_link(storage.path()));

        let doomed_dirs = storage.enumerate_doomed_directories_for_testing();
        assert_eq!(doomed_dirs.len(), 1);
        let doomed = doomed_dirs.iter().next();
        assert!(doomed.is_some_and(|path| is_link(path)));

        storage.clear_doomed();
        assert!(storage
            .enumerate_doomed_directories_for_testing()
            .is_empty());
        assert!(path_exists(&secret_file));
    }
}
