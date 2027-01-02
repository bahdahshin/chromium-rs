// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `FileUtilsWrapper` of `chrome/browser/web_applications/file_utils_wrapper.h`:
//! a wrapper over the file utilities of `base/files/file_util.h`, which a test
//! implementation can replace.
//!
//! The C++ class has virtual methods that a subclass overrides. They are the
//! methods of the [`FileUtils`] trait, whose default bodies do the real work.
//! The other methods are inherent methods of [`FileUtilsWrapper`], as in C++.
//! `base::FilePath` is `std::path::Path`, and `std::string` holding file contents
//! is `Vec<u8>`, because file contents are bytes.

use std::fs;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Component, Path};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// `base::File::Info`: the information about a file that `GetFileInfo` returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileInfo {
    /// The size of the file in bytes. Undefined when `is_directory` is true.
    pub size: i64,
    /// True if the file corresponds to a directory.
    pub is_directory: bool,
    /// True if the file corresponds to a symbolic link.
    pub is_symbolic_link: bool,
    /// The last modification time.
    pub last_modified: SystemTime,
    /// The last access time.
    pub last_accessed: SystemTime,
    /// The `st_ctime` of the file. On POSIX this is the last status change,
    /// not the creation time, as in `File::Info::FromStat`.
    pub creation_time: SystemTime,
}

/// Converts a POSIX timestamp (seconds and nanoseconds since the Unix epoch).
/// A time outside the range of `SystemTime` becomes the Unix epoch.
fn time_from_stat(seconds: i64, nanoseconds: i64) -> SystemTime {
    let magnitude = Duration::from_secs(seconds.unsigned_abs());
    let base = if seconds >= 0 {
        UNIX_EPOCH.checked_add(magnitude)
    } else {
        UNIX_EPOCH.checked_sub(magnitude)
    }
    .unwrap_or(UNIX_EPOCH);
    let nanos = Duration::from_nanos(nanoseconds.clamp(0, 999_999_999) as u64);
    base.checked_add(nanos).unwrap_or(base)
}

/// `File::Info::FromStat`, for the metadata that `fs::metadata` returns. The
/// metadata follows symbolic links, as `File::Stat` does, so `is_symbolic_link`
/// is false.
fn file_info_from_metadata(metadata: &fs::Metadata) -> FileInfo {
    FileInfo {
        size: metadata.size() as i64,
        is_directory: metadata.is_dir(),
        is_symbolic_link: metadata.file_type().is_symlink(),
        last_modified: time_from_stat(metadata.mtime(), metadata.mtime_nsec()),
        last_accessed: time_from_stat(metadata.atime(), metadata.atime_nsec()),
        creation_time: time_from_stat(metadata.ctime(), metadata.ctime_nsec()),
    }
}

/// `FilePath::ReferencesParent`: whether a `..` component is in the path.
fn references_parent(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir))
}

/// `base::DeleteFile` and `base::DeletePathRecursively` (`DoDeleteFile` on
/// POSIX). A path that does not exist counts as deleted. A directory is removed
/// only when it is empty, unless `recursive` is set.
fn delete_path(path: &Path, recursive: bool) -> bool {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
    };
    if !metadata.is_dir() {
        // A file or a symbolic link is removed itself, not what it points to.
        return match fs::remove_file(path) {
            Ok(()) => true,
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        };
    }
    if recursive {
        let Ok(entries) = fs::read_dir(path) else {
            return false;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                return false;
            };
            if !delete_path(&entry.path(), true) {
                return false;
            }
        }
    }
    match fs::remove_dir(path) {
        Ok(()) => true,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Copies a file, or a directory tree, to a path that does not exist as a file.
/// This is the fallback of `base::Move` when a rename fails.
fn copy_path(from: &Path, to: &Path) -> bool {
    let Ok(metadata) = fs::metadata(from) else {
        return false;
    };
    if !metadata.is_dir() {
        return fs::copy(from, to).is_ok();
    }
    if !fs::metadata(to).map(|m| m.is_dir()).unwrap_or(false) && fs::create_dir(to).is_err() {
        return false;
    }
    let Ok(entries) = fs::read_dir(from) else {
        return false;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return false;
        };
        if !copy_path(&entry.path(), &to.join(entry.file_name())) {
            return false;
        }
    }
    true
}

/// `base::Move` on POSIX (`MoveUnsafe`). If `to` exists, `from` must be the same
/// kind of file. The path is renamed, or copied and then removed.
fn move_unsafe(from: &Path, to: &Path) -> bool {
    if let Ok(to_metadata) = fs::metadata(to) {
        let Ok(from_metadata) = fs::metadata(from) else {
            return false;
        };
        if to_metadata.is_dir() != from_metadata.is_dir() {
            return false;
        }
    }
    if fs::rename(from, to).is_ok() {
        return true;
    }
    if !copy_path(from, to) {
        return false;
    }
    delete_path(from, true);
    true
}

/// The virtual methods of `web_app::FileUtilsWrapper`. The default bodies are the
/// real file system operations.
pub trait FileUtils {
    /// `WriteFile`: creates or truncates the file and writes all the bytes.
    fn write_file(&self, filename: &Path, file_data: &[u8]) -> bool {
        fs::write(filename, file_data).is_ok()
    }

    /// `ReadFileToString`: replaces `contents` with the bytes of the file. The
    /// contents are cleared first, and are empty if the file cannot be opened.
    fn read_file_to_string(&self, path: &Path, contents: &mut Vec<u8>) -> bool {
        contents.clear();
        if references_parent(path) {
            return false;
        }
        let Ok(mut file) = fs::File::open(path) else {
            return false;
        };
        let mut buffer = Vec::new();
        let result = file.read_to_end(&mut buffer);
        *contents = buffer;
        result.is_ok()
    }

    /// `DeleteFile`: deletes the path. With `recursive`, a directory is deleted
    /// with everything in it.
    fn delete_file(&self, path: &Path, recursive: bool) -> bool {
        delete_path(path, recursive)
    }

    /// `DeleteFileRecursively`: deletes the path and everything in it.
    fn delete_file_recursively(&self, path: &Path) -> bool {
        delete_path(path, true)
    }

    /// `AsTestFileUtils`: the test implementation, or `None` for the real one.
    fn as_test_file_utils(&self) -> Option<&dyn TestFileUtils> {
        None
    }
}

/// `web_app::TestFileUtils`. The test implementation is not in this crate, so
/// this trait is the marker that `as_test_file_utils` returns.
pub trait TestFileUtils: FileUtils {}

/// `web_app::FileUtilsWrapper`: the real file system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileUtilsWrapper;

impl FileUtilsWrapper {
    /// `PathExists`: whether the path exists, following symbolic links.
    pub fn path_exists(&self, path: &Path) -> bool {
        path.exists()
    }

    /// `DirectoryExists`: whether the path is a directory.
    pub fn directory_exists(&self, path: &Path) -> bool {
        fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
    }

    /// `CreateDirectory`: creates the directory and its missing parents. The
    /// directories are created with mode 0700, as in C++. Returns true if the
    /// directory exists at the end.
    pub fn create_directory(&self, full_path: &Path) -> bool {
        if self.directory_exists(full_path) {
            return true;
        }
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(full_path)
            .is_ok()
    }

    /// `GetFileInfo`: the information about the file, or `None` if it cannot be
    /// read. The C++ writes to an out-parameter and returns whether it succeeded.
    pub fn get_file_info(&self, file_path: &Path) -> Option<FileInfo> {
        fs::metadata(file_path)
            .ok()
            .map(|metadata| file_info_from_metadata(&metadata))
    }

    /// `Move`: renames `from_path` to `to_path`.
    pub fn move_path(&self, from_path: &Path, to_path: &Path) -> bool {
        if references_parent(from_path) || references_parent(to_path) {
            return false;
        }
        move_unsafe(from_path, to_path)
    }

    /// `IsDirectoryEmpty`: whether the directory has no entries. A path that
    /// cannot be listed counts as empty, as the C++ file enumerator gives no
    /// entries for it.
    pub fn is_directory_empty(&self, dir_path: &Path) -> bool {
        match fs::read_dir(dir_path) {
            Ok(mut entries) => entries.next().is_none(),
            Err(_) => true,
        }
    }
}

impl FileUtils for FileUtilsWrapper {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A fresh directory for a test, removed first if an earlier run left it.
    fn test_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("chrome-browser-s9-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(&dir).is_ok());
        dir
    }

    #[test]
    fn write_then_read_keeps_bytes_that_are_not_utf8() {
        let dir = test_dir("write_then_read");
        let path = dir.join("data.bin");
        let data = [0xff, 0x00, 0xfe, b'a'];
        let utils = FileUtilsWrapper;
        assert!(utils.write_file(&path, &data));
        let mut contents = vec![1, 2, 3];
        assert!(utils.read_file_to_string(&path, &mut contents));
        assert_eq!(contents, data);
        assert!(FileUtils::write_file(&utils, &path, b"second"));
        assert!(utils.read_file_to_string(&path, &mut contents));
        assert_eq!(contents, b"second");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_of_a_missing_file_fails_and_clears_contents() {
        let dir = test_dir("read_missing");
        let mut contents = b"old".to_vec();
        assert!(!FileUtilsWrapper.read_file_to_string(&dir.join("missing"), &mut contents));
        assert!(contents.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_with_parent_components_is_refused() {
        let dir = test_dir("parent_refused");
        let mut contents = Vec::new();
        let path = dir.join("..").join("x");
        assert!(!FileUtilsWrapper.read_file_to_string(&path, &mut contents));
        assert!(!FileUtilsWrapper.move_path(&dir.join("a"), &dir.join("..").join("b")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_directory_makes_parents_and_reports_existing_directories() {
        let dir = test_dir("create_directory");
        let nested = dir.join("one").join("two");
        let utils = FileUtilsWrapper;
        assert!(!utils.directory_exists(&nested));
        assert!(utils.create_directory(&nested));
        assert!(utils.directory_exists(&nested));
        assert!(utils.create_directory(&nested));
        assert!(utils.path_exists(&nested));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_directory_fails_where_a_file_is_in_the_way() {
        let dir = test_dir("create_blocked");
        let file = dir.join("file");
        assert!(FileUtilsWrapper.write_file(&file, b"x"));
        assert!(!FileUtilsWrapper.create_directory(&file.join("child")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_of_a_missing_path_succeeds() {
        let dir = test_dir("delete_missing");
        let utils = FileUtilsWrapper;
        assert!(utils.delete_file(&dir.join("missing"), false));
        assert!(utils.delete_file(&dir.join("missing"), true));
        assert!(utils.delete_file_recursively(&dir.join("missing")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn non_recursive_delete_refuses_a_non_empty_directory() {
        let dir = test_dir("delete_non_empty");
        let utils = FileUtilsWrapper;
        let sub = dir.join("sub");
        assert!(utils.create_directory(&sub));
        assert!(utils.write_file(&sub.join("f"), b"x"));
        assert!(!utils.delete_file(&sub, false));
        assert!(utils.path_exists(&sub.join("f")));
        assert!(utils.delete_file(&sub, true));
        assert!(!utils.path_exists(&sub));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn non_recursive_delete_removes_an_empty_directory_and_a_file() {
        let dir = test_dir("delete_empty");
        let utils = FileUtilsWrapper;
        let empty = dir.join("empty");
        assert!(utils.create_directory(&empty));
        assert!(utils.delete_file(&empty, false));
        assert!(!utils.path_exists(&empty));
        let file = dir.join("file");
        assert!(utils.write_file(&file, b"x"));
        assert!(utils.delete_file(&file, false));
        assert!(!utils.path_exists(&file));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn is_directory_empty_reports_entries() {
        let dir = test_dir("is_empty");
        let utils = FileUtilsWrapper;
        assert!(utils.is_directory_empty(&dir));
        assert!(utils.write_file(&dir.join("f"), b"x"));
        assert!(!utils.is_directory_empty(&dir));
        assert!(utils.is_directory_empty(&dir.join("missing")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_renames_a_file_and_refuses_a_kind_mismatch() {
        let dir = test_dir("move");
        let utils = FileUtilsWrapper;
        let from = dir.join("from");
        let to = dir.join("to");
        assert!(utils.write_file(&from, b"moved"));
        assert!(utils.move_path(&from, &to));
        assert!(!utils.path_exists(&from));
        let mut contents = Vec::new();
        assert!(utils.read_file_to_string(&to, &mut contents));
        assert_eq!(contents, b"moved");

        let sub = dir.join("sub");
        assert!(utils.create_directory(&sub));
        assert!(utils.write_file(&dir.join("file2"), b"x"));
        assert!(!utils.move_path(&dir.join("file2"), &sub));
        assert!(utils.path_exists(&dir.join("file2")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_of_a_directory_keeps_its_contents() {
        let dir = test_dir("move_dir");
        let utils = FileUtilsWrapper;
        let src = dir.join("src");
        assert!(utils.create_directory(&src.join("inner")));
        assert!(utils.write_file(&src.join("inner").join("f"), b"deep"));
        assert!(utils.move_path(&src, &dir.join("dst")));
        let mut contents = Vec::new();
        assert!(utils.read_file_to_string(&dir.join("dst").join("inner").join("f"), &mut contents));
        assert_eq!(contents, b"deep");
        assert!(!utils.path_exists(&src));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_info_reports_size_and_kind() {
        let dir = test_dir("file_info");
        let utils = FileUtilsWrapper;
        let file = dir.join("f");
        assert!(utils.write_file(&file, b"12345"));
        let info = utils.get_file_info(&file).expect("file info");
        assert_eq!(info.size, 5);
        assert!(!info.is_directory);
        assert!(!info.is_symbolic_link);
        let dir_info = utils.get_file_info(&dir).expect("directory info");
        assert!(dir_info.is_directory);
        assert!(utils.get_file_info(&dir.join("missing")).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_real_utilities_are_not_test_utilities() {
        assert!(FileUtilsWrapper.as_test_file_utils().is_none());
    }

    #[test]
    fn epoch_conversion_handles_negative_seconds() {
        assert_eq!(time_from_stat(0, 0), UNIX_EPOCH);
        assert_eq!(time_from_stat(1, 500), UNIX_EPOCH + Duration::new(1, 500));
        assert_eq!(time_from_stat(-1, 0), UNIX_EPOCH - Duration::from_secs(1));
    }

    #[test]
    fn write_through_a_custom_implementation() {
        struct Refuses;
        impl FileUtils for Refuses {
            fn write_file(&self, _filename: &Path, _file_data: &[u8]) -> bool {
                false
            }
        }
        let utils: &dyn FileUtils = &Refuses;
        assert!(!utils.write_file(Path::new("/nonexistent/x"), b"x"));
        assert!(utils.as_test_file_utils().is_none());
    }
}
