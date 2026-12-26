// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/cache_util.{h,cc}` and `cache_util_posix.cc`: the
//! cache directory operations and the preferred cache size.
//!
//! The C++ code uses `base::` file utilities, a thread pool, and `*at()` calls
//! that act on file descriptors. Safe Rust has no `*at()` calls, so the
//! deletion walks paths with `symlink_metadata`, which does not follow
//! symbolic links. The background work is posted to a `SequencedTaskRunner`
//! that the caller supplies, in place of the thread pool. Sizes are byte counts
//! in an `i64`.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use net_base_s4::cache_type::CacheType;
use net_http_s4::disk_cache::MAX_WEB_UI_CODE_CACHE_SIZE;
use net_http_s4::external::{OnceClosure, SequencedTaskRunner};

/// `kChangeGeneratedCodeCacheSizeExperiment`: an experiment to increase the
/// size of the generated code cache. It is disabled by default.
pub const CHANGE_GENERATED_CODE_CACHE_SIZE_EXPERIMENT: Feature = Feature {
    name: "ChangeGeneratedCodeCacheSize",
    enabled_by_default: false,
};

/// The `percent_relative_size` parameter of the experiment, with the default of
/// 400.
pub const PERCENT_RELATIVE_SIZE_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &CHANGE_GENERATED_CODE_CACHE_SIZE_EXPERIMENT,
    name: "percent_relative_size",
    default: 400,
};

/// `kDefaultCacheSize`: 80 MiB. The blockfile backend uses it, partly for
/// tests.
pub const DEFAULT_CACHE_SIZE: i64 = 80 * 1024 * 1024;

/// The number of old folders that a cleanup may leave, `kMaxOldFolders`.
const MAX_OLD_FOLDERS: i32 = 100;

/// `DiskSpace`: the disk space of a path, `base::SysInfo::AmountOfDiskSpace`.
/// The operating system call is the caller's.
pub trait DiskSpace {
    /// The available bytes on the disk that holds `path`, or `None` if they are
    /// not known.
    fn available_bytes(&self, path: &Path) -> Option<i64>;
}

/// `path.ReferencesParent()`: true if `path` has a `..` component.
fn references_parent(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir))
}

/// `FilePath::StripTrailingSeparators()`. A root `/` stays as it is.
fn strip_trailing_separators(path: &Path) -> PathBuf {
    let bytes = path.as_os_str().as_bytes();
    let mut end = bytes.len();
    while end > 1 && bytes[end - 1] == b'/' {
        end -= 1;
    }
    PathBuf::from(OsStr::from_bytes(&bytes[..end]))
}

/// `FilePath::DirName()`: the directory that holds `path`, or `.` if there is
/// none.
fn dir_name(path: &Path) -> PathBuf {
    match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => PathBuf::from("."),
        Some(parent) => parent.to_path_buf(),
        None => path.to_path_buf(),
    }
}

/// `SafeBaseName::Create(path)`: the last component of `path`, if it is a
/// name that is safe to append to a directory.
fn safe_base_name(path: &Path) -> Option<OsString> {
    let name = path.file_name()?;
    if name == "." || name == ".." {
        return None;
    }
    Some(name.to_os_string())
}

/// `base::PathExists`: true if `path` exists. Symbolic links are followed.
pub fn path_exists(path: &Path) -> bool {
    fs::metadata(path).is_ok()
}

/// `base::DirectoryExists`: true if `path` is a directory. Symbolic links are
/// followed.
pub fn directory_exists(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

/// `base::IsLink`: true if `path` is a symbolic link.
pub fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// `base::ReplaceFile`, on POSIX: a rename.
fn replace_file(from: &Path, to: &Path) -> bool {
    fs::rename(from, to).is_ok()
}

/// `GetPrefixedName(path, basename, index)`: `path/old_<basename>_<index>`, for
/// `index` as three decimal digits or more. For example, `/foo`, `bar` and 5
/// give `/foo/old_bar_005`.
fn get_prefixed_name(path: &Path, basename: &OsStr, index: i32) -> PathBuf {
    let mut filename = OsString::from("old_");
    filename.push(basename);
    filename.push(format!("_{index:03}"));
    path.join(filename)
}

/// `GetTempCacheName(dirname, basename)`: the first name of the old folders
/// that is free. An empty result is `None`.
fn get_temp_cache_name(dirname: &Path, basename: &OsStr) -> Option<PathBuf> {
    // We'll attempt to have up to kMaxOldFolders folders for deletion.
    for i in 0..MAX_OLD_FOLDERS {
        let to_delete = get_prefixed_name(dirname, basename, i);
        if !path_exists(&to_delete) && !is_link(&to_delete) {
            return Some(to_delete);
        }
    }
    None
}

/// `CleanupTemporaryDirectories(path)`: deletes the old folders of `path`.
fn cleanup_temporary_directories(path: &Path) {
    let dirname = dir_name(path);
    let Some(basename) = safe_base_name(path) else {
        return;
    };
    for i in 0..MAX_OLD_FOLDERS {
        let to_delete = get_prefixed_name(&dirname, &basename, i);
        delete_cache(&to_delete, true);
    }
}

/// `MoveDirectoryToTemporaryDirectory(path)`.
fn move_directory_to_temporary_directory(path: &Path) -> bool {
    if path.as_os_str().is_empty() || is_link(path) {
        return false;
    }
    let dirname = dir_name(path);
    let Some(basename) = safe_base_name(path) else {
        return false;
    };
    let Some(destination) = get_temp_cache_name(&dirname, &basename) else {
        return false;
    };
    move_cache(path, &destination)
}

/// `CleanupDirectoryInternal(path)`: renames the cache directory to an old
/// folder, and posts the deletion of the old folders to `background`. The
/// rename result is returned.
fn cleanup_directory_internal(background: &dyn SequencedTaskRunner, path: &Path) -> bool {
    let path_to_pass = strip_trailing_separators(path);
    let result = move_directory_to_temporary_directory(&path_to_pass);
    let to_clean = path_to_pass.clone();
    background.post_task(Box::new(move || cleanup_temporary_directories(&to_clean)));
    result
}

/// `internal::DeleteCacheContents(path)`: deletes all entries inside `path`,
/// without removing `path`. Returns true if `path` does not exist or all its
/// entries were deleted. Returns false if `path` is a symbolic link, is not a
/// directory, or a deletion fails.
pub fn delete_cache_contents(path: &Path) -> bool {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(err) => return err.kind() == ErrorKind::NotFound,
    };
    // A symbolic link fails to open as a directory, without following it.
    if !metadata.is_dir() {
        return false;
    }
    match fs::read_dir(path) {
        Ok(entries) => delete_directory_contents(entries),
        Err(err) => err.kind() == ErrorKind::NotFound,
    }
}

/// `DeleteDirectoryContents`: deletes every entry that `entries` lists. It
/// returns false at the first failure, or if listing fails.
fn delete_directory_contents(entries: fs::ReadDir) -> bool {
    for entry in entries {
        let Ok(entry) = entry else {
            return false;
        };
        if !delete_entry_at(&entry.path()) {
            return false;
        }
    }
    true
}

/// `DeleteEntryAt`: deletes `path`, which may be a file, a symbolic link or a
/// directory with its contents. A path that does not exist counts as deleted.
fn delete_entry_at(path: &Path) -> bool {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(err) => return err.kind() == ErrorKind::NotFound,
    };
    if !metadata.is_dir() {
        return match fs::remove_file(path) {
            Ok(()) => true,
            Err(err) => err.kind() == ErrorKind::NotFound,
        };
    }
    match fs::read_dir(path) {
        Ok(entries) => {
            if !delete_directory_contents(entries) {
                return false;
            }
        }
        Err(err) => {
            if err.kind() != ErrorKind::NotFound {
                return false;
            }
        }
    }
    match fs::remove_dir(path) {
        Ok(()) => true,
        Err(err) => err.kind() == ErrorKind::NotFound,
    }
}

/// `base::DeletePathRecursively`: deletes `path`, and its contents if it is a
/// directory. A symbolic link is deleted, not followed. A path that does not
/// exist counts as deleted.
fn delete_path_recursively(path: &Path) -> bool {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(err) => return err.kind() == ErrorKind::NotFound,
    };
    let result = if metadata.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match result {
        Ok(()) => true,
        Err(err) => err.kind() == ErrorKind::NotFound,
    }
}

/// `DeleteCache(path, remove_folder)`: deletes the cache files that are stored
/// in `path`, and optionally the folder itself. Returns true if all targeted
/// entries were deleted or did not exist.
pub fn delete_cache(path: &Path, remove_folder: bool) -> bool {
    if path.as_os_str().is_empty() || references_parent(path) {
        return false;
    }
    let stripped_path = strip_trailing_separators(path);
    if remove_folder {
        // "Unable to delete cache folder" is logged in C++.
        return delete_path_recursively(&stripped_path);
    }
    // "Unable to delete cache" is logged in C++.
    delete_cache_contents(&stripped_path)
}

/// `MoveCache(from_path, to_path)`: moves the cache files from `from_path` to
/// `to_path`. It fails if `from_path` is not a regular directory, if the
/// destination exists, or if the operation is not allowed. It is a rename
/// without a copy fallback. On ChromeOS, the items are moved one by one, and
/// the cache directory stays.
pub fn move_cache(from_path: &Path, to_path: &Path) -> bool {
    if from_path.as_os_str().is_empty()
        || to_path.as_os_str().is_empty()
        || references_parent(from_path)
        || references_parent(to_path)
    {
        return false;
    }
    let stripped_from = strip_trailing_separators(from_path);
    let stripped_to = strip_trailing_separators(to_path);
    if is_link(&stripped_from)
        || !directory_exists(&stripped_from)
        || is_link(&stripped_to)
        || path_exists(&stripped_to)
    {
        return false;
    }
    // The ChromeOS branch. It is not used in the Linux build, which is ported.
    const IS_CHROMEOS: bool = false;
    if IS_CHROMEOS {
        // For ChromeOS, the cache directory is not renamed: the encrypted
        // file system would then recreate it under encrypted names, and the
        // entries could not be seen while the file system is unmounted.
        if fs::create_dir_all(&stripped_to).is_err() || is_link(&stripped_to) {
            // "Unable to create destination cache directory" is logged in C++.
            return false;
        }
        // A listing error stops the enumeration, as `FileEnumerator` does.
        let entries = match fs::read_dir(&stripped_from) {
            Ok(entries) => entries.map_while(Result::ok).collect::<Vec<_>>(),
            Err(_) => Vec::new(),
        };
        for entry in entries {
            let name = entry.path();
            if is_link(&name) || is_link(&stripped_from) || is_link(&stripped_to) {
                // "Unable to move cache item" is logged in C++.
                return false;
            }
            let destination = stripped_to.join(entry.file_name());
            if !replace_file(&name, &destination) {
                return false;
            }
        }
        true
    } else {
        // The destination is on the same file system, so the rename is used
        // directly, and not a copy and delete.
        replace_file(&stripped_from, &stripped_to)
    }
}

/// `CleanupDirectory(path, callback)`: deletes the directory `path` by renaming
/// it, and then deleting the old folders in the background. `callback` gets the
/// result of the rename, and runs on `reply`.
///
/// In C++, the rename runs on a new sequenced task runner, and the reply is
/// posted to the current sequence. Here the rename runs on the calling thread,
/// and the reply is posted to `reply`.
pub fn cleanup_directory(
    background: &dyn SequencedTaskRunner,
    reply: &dyn SequencedTaskRunner,
    path: &Path,
    callback: Box<dyn FnOnce(bool)>,
) {
    let result = cleanup_directory_internal(background, path);
    let reply_task: OnceClosure = Box::new(move || callback(result));
    reply.post_task(reply_task);
}

/// `CleanupDirectorySync(path)`: runs the rename of [`cleanup_directory`]
/// synchronously. The old folders are deleted on `background`.
pub fn cleanup_directory_sync(background: &dyn SequencedTaskRunner, path: &Path) -> bool {
    cleanup_directory_internal(background, path)
}

/// `PreferredCacheSizeInternal(available)`: the size for `available` bytes of
/// free space.
fn preferred_cache_size_internal(available: i64) -> i64 {
    let default = DEFAULT_CACHE_SIZE;
    // Return 80% of the available space if there is not enough space to use
    // kDefaultCacheSize.
    if available < default * 10 / 8 {
        return available.saturating_mul(8) / 10;
    }
    // Return kDefaultCacheSize if it uses 10% to 80% of the available space.
    if available < default * 10 {
        return default;
    }
    // Return 10% of the available space if the target size (2.5 *
    // kDefaultCacheSize) is more than 10%.
    if available < default * 25 {
        return available / 10;
    }
    // Return the target size (2.5 * kDefaultCacheSize) if it uses 10% to 1% of
    // the available space.
    if available < default * 250 {
        return default * 5 / 2;
    }
    // Return 1% of the available space.
    available / 100
}

/// `PreferredCacheSize(available, type)`: the preferred maximum size of the
/// cache, given the available disk space, if it is known, and the cache type.
/// The experiment is read from `features`.
pub fn preferred_cache_size(
    features: &FeatureList,
    available: Option<i64>,
    cache_type: CacheType,
) -> i64 {
    // Percent of the cache size to use, relative to the default size. "100"
    // means to use 100% of the default size.
    let mut percent_relative_size: i64 = 100;
    // The size varies by platform (see go/change-disk-cache-size-results-2024).
    // Linux is not Windows, so the size is 400% for the disk cache.
    if cache_type == CacheType::DiskCache {
        percent_relative_size = 400;
    }
    if features.is_enabled(&CHANGE_GENERATED_CODE_CACHE_SIZE_EXPERIMENT)
        && cache_type == CacheType::GeneratedByteCodeCache
    {
        percent_relative_size = i64::from(PERCENT_RELATIVE_SIZE_PARAM.get(features));
    }
    // Clamp the scaling, as a safety check, to avoid overflow.
    percent_relative_size = percent_relative_size.clamp(100, 400);

    let scaled_default_disk_cache_size = DEFAULT_CACHE_SIZE * percent_relative_size / 100;

    let mut preferred_cache_size = scaled_default_disk_cache_size;
    // If the available disk space is known, use it to compute a better value.
    if let Some(available) = available {
        preferred_cache_size = preferred_cache_size_internal(available);
        // If the preferred cache size is less than 20% of the available space,
        // scale it for the field trial, capping the scaled value at 20% of the
        // available space.
        if preferred_cache_size < available / 5 {
            preferred_cache_size = preferred_cache_size.saturating_mul(percent_relative_size) / 100;
            preferred_cache_size = preferred_cache_size.min(available / 5);
        }
    }

    // Limit the cache size to somewhat less than INT32_MAX, to avoid overflows
    // in the cache backends. The 4x limit comes from the blockfile backend: "Let's
    // not use more than the default size while we tune-up the performance of
    // bigger caches."
    let mut size_limit = scaled_default_disk_cache_size.saturating_mul(4);
    // Native code entries can be large, so the limit is 50% larger for them.
    if cache_type == CacheType::GeneratedNativeCodeCache {
        size_limit = (size_limit / 2) * 3;
    } else if cache_type == CacheType::GeneratedWebuiByteCodeCache {
        size_limit = size_limit.min(i64::from(MAX_WEB_UI_CODE_CACHE_SIZE));
    }
    // DCHECK(size_limit < INT32_MAX).
    debug_assert!(size_limit < i64::from(i32::MAX));
    // The C++ result is a `uint32_t`.
    i64::from(preferred_cache_size.min(size_limit) as u32)
}

/// `PreferredCacheSizeForPath(path, type)`: the preferred maximum size of the
/// cache at `path`, given the disk space of `path`.
pub fn preferred_cache_size_for_path(
    features: &FeatureList,
    disk_space: &dyn DiskSpace,
    path: &Path,
    cache_type: CacheType,
) -> i64 {
    preferred_cache_size(features, disk_space.available_bytes(path), cache_type)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// A sequenced task runner for the tests. Tasks run when the test calls
    /// `run_until_idle`.
    #[derive(Default)]
    struct TestRunner {
        tasks: RefCell<VecDeque<OnceClosure>>,
    }

    impl TestRunner {
        /// Runs the posted tasks, including the ones they post. No borrow is held
        /// while a task runs.
        fn run_until_idle(&self) {
            loop {
                let task = self.tasks.borrow_mut().pop_front();
                let Some(task) = task else {
                    break;
                };
                task();
            }
        }
    }

    impl SequencedTaskRunner for TestRunner {
        fn post_task(&self, task: OnceClosure) {
            self.tasks.borrow_mut().push_back(task);
        }
    }

    /// The test fixture of `CacheUtilTest`: a unique temporary directory, removed
    /// when the test ends.
    struct Fixture {
        tmp: PathBuf,
        cache_dir: PathBuf,
        file1: PathBuf,
        file2: PathBuf,
        dir1: PathBuf,
        file3: PathBuf,
        dest_dir: PathBuf,
        runner: TestRunner,
    }

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    impl Fixture {
        fn new() -> Self {
            let n = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
            let tmp = std::env::temp_dir()
                .join(format!("disk-cache-cache-util-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&tmp);
            fs::create_dir_all(&tmp).expect("create the temporary directory");
            let cache_dir = tmp.join("Cache");
            let file1 = cache_dir.join("file01");
            let file2 = cache_dir.join(".file02");
            let dir1 = cache_dir.join("dir01");
            let file3 = dir1.join("file03");
            fs::create_dir_all(&cache_dir).expect("create the cache directory");
            fs::write(&file1, b"").expect("create file01");
            fs::write(&file2, b"").expect("create .file02");
            fs::create_dir_all(&dir1).expect("create dir01");
            fs::write(&file3, b"").expect("create file03");
            let dest_dir = tmp.join("old_Cache_001");
            Self {
                tmp,
                cache_dir,
                file1,
                file2,
                dir1,
                file3,
                dest_dir,
                runner: TestRunner::default(),
            }
        }

        /// A path with a trailing separator, `AsEndingWithSeparator`.
        fn with_separator(path: &Path) -> PathBuf {
            PathBuf::from(format!("{}/", path.display()))
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    #[test]
    fn move_cache() {
        let f = Fixture::new();
        assert!(super::move_cache(&f.cache_dir, &f.dest_dir));
        assert!(path_exists(&f.dest_dir));
        assert!(path_exists(&f.dest_dir.join("file01")));
        assert!(path_exists(&f.dest_dir.join(".file02")));
        assert!(path_exists(&f.dest_dir.join("dir01")));
        // Not on ChromeOS: the old cache is gone.
        assert!(!path_exists(&f.cache_dir));
        assert!(!path_exists(&f.file1));
        assert!(!path_exists(&f.file2));
        assert!(!path_exists(&f.dir1));
    }

    #[test]
    fn delete_cache() {
        let f = Fixture::new();
        assert!(super::delete_cache(&f.cache_dir, false));
        assert!(path_exists(&f.cache_dir)); // The cache dir stays.
        assert!(!path_exists(&f.dir1));
        assert!(!path_exists(&f.file1));
        assert!(!path_exists(&f.file2));
        assert!(!path_exists(&f.file3));
    }

    #[test]
    fn delete_cache_and_dir() {
        let f = Fixture::new();
        assert!(super::delete_cache(&f.cache_dir, true));
        assert!(!path_exists(&f.cache_dir)); // The cache dir is gone.
        assert!(!path_exists(&f.dir1));
        assert!(!path_exists(&f.file1));
        assert!(!path_exists(&f.file2));
        assert!(!path_exists(&f.file3));
    }

    #[test]
    fn cleanup_directory() {
        let f = Fixture::new();
        let result = Rc::new(Cell::new(None));
        let seen = Rc::clone(&result);
        super::cleanup_directory(
            &f.runner,
            &f.runner,
            &f.cache_dir,
            Box::new(move |ok| seen.set(Some(ok))),
        );
        f.runner.run_until_idle();
        assert_eq!(result.get(), Some(true));
        // The cache directory was renamed to an old folder, which is deleted in
        // the background. Nothing is left in the temporary directory.
        let entries: Vec<_> = fs::read_dir(&f.tmp).expect("list").collect();
        assert!(entries.is_empty(), "left: {entries:?}");
    }

    /// Sets the permission bits of `path`, as `SetPosixFilePermissions` does.
    #[cfg(unix)]
    fn set_mode(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
            .expect("set the permissions of the test directory");
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_directory_succeeds_when_target_directory_is_inaccessible() {
        let f = Fixture::new();
        // A child directory is made inaccessible, so the background deletion
        // cannot remove it. Renaming `cache_dir` itself still succeeds.
        set_mode(&f.dir1, 0);
        set_mode(&f.cache_dir, 0);
        let result = Rc::new(Cell::new(None));
        let seen = Rc::clone(&result);
        super::cleanup_directory(
            &f.runner,
            &f.runner,
            &f.cache_dir,
            Box::new(move |ok| seen.set(Some(ok))),
        );
        f.runner.run_until_idle();
        // Restore the permissions, so that the fixture can be removed. The
        // folder may have been deleted, so a failure here is ignored.
        use std::os::unix::fs::PermissionsExt;
        let old_dir = f.tmp.join("old_Cache_000");
        for path in [old_dir.clone(), old_dir.join("dir01")] {
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
        }
        assert_eq!(result.get(), Some(true));
        assert!(!path_exists(&f.cache_dir));
    }

    #[test]
    fn cleanup_directory_sync_moves_and_cleans() {
        let f = Fixture::new();
        assert!(super::cleanup_directory_sync(&f.runner, &f.cache_dir));
        f.runner.run_until_idle();
        assert!(!path_exists(&f.cache_dir));
        assert!(!path_exists(&f.tmp.join("old_Cache_000")));
    }

    #[test]
    fn move_cache_fails_for_symlink_and_pre_existing_destination() {
        let f = Fixture::new();
        let external_dir = f.tmp.join("external_dir");
        fs::create_dir_all(&external_dir).expect("create external");
        let sample_file = external_dir.join("sample_data.txt");
        fs::write(&sample_file, b"sample_data").expect("write sample");
        fs::remove_dir_all(&f.cache_dir).expect("remove cache");
        symlink(&external_dir, &f.cache_dir).expect("symlink cache");
        assert!(!super::move_cache(&f.cache_dir, &f.dest_dir));
        assert!(!super::move_cache(
            &Fixture::with_separator(&f.cache_dir),
            &f.dest_dir
        ));
        assert!(!path_exists(&f.dest_dir));
        // A pre-existing destination directory fails without copying.
        fs::create_dir_all(&f.dest_dir).expect("create destination");
        assert!(!super::move_cache(&f.cache_dir, &f.dest_dir));
        assert!(fs::read_dir(&f.dest_dir).expect("list").next().is_none());
        fs::remove_dir_all(&f.dest_dir).expect("remove destination");
        // A destination that is a symlink is rejected.
        let real_source = f.tmp.join("RealCache");
        fs::create_dir_all(&real_source).expect("create real source");
        symlink(f.tmp.join("missing_target"), &f.dest_dir).expect("symlink destination");
        assert!(!super::move_cache(&real_source, &f.dest_dir));
        assert_eq!(fs::read(&sample_file).expect("read sample"), b"sample_data");
    }

    #[test]
    fn cleanup_directory_skips_symlink_slots() {
        let f = Fixture::new();
        let external_dir = f.tmp.join("external_dir");
        fs::create_dir_all(&external_dir).expect("create external");
        let sample_file = external_dir.join("sample_data.txt");
        fs::write(&sample_file, b"sample_data").expect("write sample");
        fs::remove_dir_all(&f.cache_dir).expect("remove cache");
        symlink(&external_dir, &f.cache_dir).expect("symlink cache");
        // A symbolic link as the cache directory is not renamed.
        let result = Rc::new(Cell::new(None));
        let seen = Rc::clone(&result);
        super::cleanup_directory(
            &f.runner,
            &f.runner,
            &f.cache_dir,
            Box::new(move |ok| seen.set(Some(ok))),
        );
        f.runner.run_until_idle();
        assert_eq!(result.get(), Some(false));
        assert!(!path_exists(&f.tmp.join("old_Cache_000")));
        // Restore a real cache directory while old_Cache_000 is a dangling symlink.
        fs::remove_file(&f.cache_dir).expect("remove cache link");
        fs::create_dir_all(&f.cache_dir).expect("create cache");
        fs::write(&f.file1, b"cached_entry").expect("write entry");
        let broken_temp_link = f.tmp.join("old_Cache_000");
        symlink(f.tmp.join("nonexistent"), &broken_temp_link).expect("broken link");
        let result = Rc::new(Cell::new(None));
        let seen = Rc::clone(&result);
        super::cleanup_directory(
            &f.runner,
            &f.runner,
            &f.cache_dir,
            Box::new(move |ok| seen.set(Some(ok))),
        );
        f.runner.run_until_idle();
        assert_eq!(result.get(), Some(true));
        assert!(!is_link(&broken_temp_link));
        assert_eq!(fs::read(&sample_file).expect("read sample"), b"sample_data");
    }

    #[test]
    fn delete_cache_handles_symlink_paths() {
        let f = Fixture::new();
        let external_dir = f.tmp.join("external_dir");
        fs::create_dir_all(&external_dir).expect("create external");
        let sample_file = external_dir.join("sample_data.txt");
        fs::write(&sample_file, b"sample_data").expect("write sample");
        fs::remove_dir_all(&f.cache_dir).expect("remove cache");
        symlink(&external_dir, &f.cache_dir).expect("symlink cache");
        assert!(!super::delete_cache(&f.cache_dir, false));
        assert!(!super::delete_cache(
            &Fixture::with_separator(&f.cache_dir),
            false
        ));
        assert!(is_link(&f.cache_dir));
        assert!(path_exists(&sample_file));
        assert!(super::delete_cache(
            &Fixture::with_separator(&f.cache_dir),
            true
        ));
        assert!(!is_link(&f.cache_dir));
        assert!(path_exists(&sample_file));

        // Deleting the contents of a real directory with a child symlink and a
        // nested subdirectory unlinks the link and removes the subdirectory,
        // without affecting the link target.
        fs::create_dir_all(&f.cache_dir).expect("create cache");
        let child_link = f.cache_dir.join("child_link");
        symlink(&external_dir, &child_link).expect("child link");
        let nested_dir = f.cache_dir.join("nested_dir");
        fs::create_dir_all(&nested_dir).expect("nested dir");
        fs::write(nested_dir.join("nested_file"), b"nested").expect("nested file");
        assert!(super::delete_cache(&f.cache_dir, false));
        assert!(path_exists(&f.cache_dir));
        assert!(!is_link(&child_link));
        assert!(!path_exists(&nested_dir));
        assert!(path_exists(&sample_file));

        // Deleting the contents of a dangling symlink or a regular file fails.
        let dangling_link = f.tmp.join("dangling_link");
        symlink(f.tmp.join("missing_target"), &dangling_link).expect("dangling");
        assert!(!super::delete_cache(&dangling_link, false));
        assert!(is_link(&dangling_link));
        assert!(!super::delete_cache(&sample_file, false));
        assert!(path_exists(&sample_file));

        // Deleting the contents of a directory that does not exist is a no-op.
        assert!(super::delete_cache(&f.tmp.join("missing_cache"), false));
    }

    #[test]
    fn ancestor_symlink_allowed() {
        let f = Fixture::new();
        let real_parent = f.tmp.join("real_parent");
        let symlink_parent = f.tmp.join("symlink_parent");
        fs::create_dir_all(&real_parent).expect("real parent");
        symlink(&real_parent, &symlink_parent).expect("symlink parent");
        let cache_under_link = symlink_parent.join("SubCache");
        fs::create_dir_all(&cache_under_link).expect("sub cache");
        let entry_file = cache_under_link.join("entry01");
        fs::write(&entry_file, b"entry_data").expect("entry");
        assert!(super::delete_cache(&cache_under_link, false));
        assert!(directory_exists(&cache_under_link));
        assert!(!path_exists(&entry_file));
        fs::write(&entry_file, b"entry_data").expect("entry again");
        let moved_cache = symlink_parent.join("MovedSubCache");
        assert!(super::move_cache(&cache_under_link, &moved_cache));
        assert!(path_exists(&moved_cache.join("entry01")));
    }

    /// The table of `PreferredCacheSize`: the sizes for the available disk space
    /// and the expected results for each experiment percentage.
    struct SizeCase {
        available: Option<i64>,
        expected_100: i64,
        expected_200: i64,
        expected_250: i64,
        expected_300: i64,
        expected_400: i64,
    }

    fn mib(n: i64) -> i64 {
        n * 1024 * 1024
    }

    fn size_cases() -> Vec<SizeCase> {
        let case = |available, e100, e200, e250, e300, e400| SizeCase {
            available,
            expected_100: e100,
            expected_200: e200,
            expected_250: e250,
            expected_300: e300,
            expected_400: e400,
        };
        vec![
            case(None, mib(80), mib(160), mib(200), mib(240), mib(320)),
            // 0 produces 0.
            case(Some(0), 0, 0, 0, 0, 0),
            // The cache is 80% of the available space, when the default cache
            // size is larger than 80% of the available space.
            case(Some(mib(50)), mib(40), mib(40), mib(40), mib(40), mib(40)),
            // The cache is the default size, when the default size is 10% to 80%
            // of the available space.
            case(Some(mib(100)), mib(80), mib(80), mib(80), mib(80), mib(80)),
            case(Some(mib(200)), mib(80), mib(80), mib(80), mib(80), mib(80)),
            // The cache is 10% of the available space, if 2.5 * the default size
            // is more than 10% of the available space.
            case(
                Some(mib(1000)),
                mib(100),
                mib(200),
                mib(200),
                mib(200),
                mib(200),
            ),
            case(
                Some(mib(2000)),
                mib(200),
                mib(400),
                mib(400),
                mib(400),
                mib(400),
            ),
            // The cache is 2.5 * the default size if it uses 1% to 10% of the
            // available space.
            case(
                Some(mib(10000)),
                mib(200),
                mib(400),
                mib(500),
                mib(600),
                mib(800),
            ),
            // Otherwise, the cache is 1% of the available space.
            case(
                Some(mib(20000)),
                mib(200),
                mib(400),
                mib(500),
                mib(600),
                mib(800),
            ),
            // Until it runs into the cache size cap.
            case(
                Some(mib(32000)),
                mib(320),
                mib(640),
                mib(800),
                mib(960),
                mib(1280),
            ),
            case(
                Some(mib(50000)),
                mib(320),
                mib(640),
                mib(800),
                mib(960),
                mib(1280),
            ),
        ]
    }

    #[test]
    fn preferred_cache_size_table() {
        // The size of the HTTP cache is multiplied by 4 by default, on Linux.
        let features = FeatureList::default();
        for test_case in size_cases() {
            assert_eq!(
                test_case.expected_400,
                preferred_cache_size(&features, test_case.available, CacheType::DiskCache)
            );
            // The WebUI code cache is never more than 5 MB.
            let expected_webui = mib(5).min(test_case.expected_400);
            assert_eq!(
                expected_webui,
                preferred_cache_size(
                    &features,
                    test_case.available,
                    CacheType::GeneratedWebuiByteCodeCache
                )
            );
        }
        // The size cap is 50% higher for native code caches.
        assert_eq!(
            (mib(320) / 2) * 3,
            preferred_cache_size(
                &features,
                Some(mib(50000)),
                CacheType::GeneratedNativeCodeCache
            )
        );
    }

    #[test]
    fn preferred_cache_size_table_with_experiment() {
        for cache_size_experiment in [100, 200, 250, 300, 400] {
            let mut features = FeatureList::default();
            features.set_enabled(&CHANGE_GENERATED_CODE_CACHE_SIZE_EXPERIMENT, true);
            features.set_param(
                &CHANGE_GENERATED_CODE_CACHE_SIZE_EXPERIMENT,
                "percent_relative_size",
                &cache_size_experiment.to_string(),
            );
            for test_case in size_cases() {
                let expected = match cache_size_experiment {
                    100 => test_case.expected_100,
                    200 => test_case.expected_200,
                    250 => test_case.expected_250,
                    300 => test_case.expected_300,
                    _ => test_case.expected_400,
                };
                // The generated byte code cache is scaled by the experiment.
                assert_eq!(
                    expected,
                    preferred_cache_size(
                        &features,
                        test_case.available,
                        CacheType::GeneratedByteCodeCache
                    )
                );
                // Other caches are not scaled by the experiment.
                assert_eq!(
                    test_case.expected_400,
                    preferred_cache_size(&features, test_case.available, CacheType::DiskCache)
                );
                // The WebUI code cache is not scaled, and is never more than 5 MB.
                assert_eq!(
                    mib(5).min(test_case.expected_100),
                    preferred_cache_size(
                        &features,
                        test_case.available,
                        CacheType::GeneratedWebuiByteCodeCache
                    )
                );
            }
            // The size cap is 50% higher for native code caches, and it is not scaled
            // by the experiment.
            assert_eq!(
                (mib(320) / 2) * 3,
                preferred_cache_size(
                    &features,
                    Some(mib(50000)),
                    CacheType::GeneratedNativeCodeCache
                )
            );
        }
        // No explicit percent_relative_size is the default behaviour.
        let mut features = FeatureList::default();
        features.set_enabled(&CHANGE_GENERATED_CODE_CACHE_SIZE_EXPERIMENT, true);
        for test_case in size_cases() {
            assert_eq!(
                test_case.expected_400,
                preferred_cache_size(
                    &features,
                    test_case.available,
                    CacheType::GeneratedByteCodeCache
                )
            );
        }
        assert_eq!(
            (mib(320) / 2) * 3,
            preferred_cache_size(
                &features,
                Some(mib(50000)),
                CacheType::GeneratedNativeCodeCache
            )
        );
    }

    fn path_exists(path: &Path) -> bool {
        super::path_exists(path)
    }

    fn directory_exists(path: &Path) -> bool {
        super::directory_exists(path)
    }

    fn is_link(path: &Path) -> bool {
        super::is_link(path)
    }
}
