// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/on_device_translation/service/file_operation_proxy_impl.h` and
//! `.cc`: the file operations of the on-device translation service, limited to
//! the files of the packages it was given.
//!
//! The mojo interface `mojom::FileOperationProxy` is not in the crates, so the
//! methods are plain methods that take the callbacks. `mojo::ReportBadMessage`
//! is the [`BadMessageReporter`] trait, which the caller supplies.

use std::fs::File;
use std::path::{Component, Path, PathBuf};

/// `mojo::ReportBadMessage`: reports a message that the peer should not have
/// sent. The C++ closes the pipe; the caller decides what that means here.
pub trait BadMessageReporter {
    /// Reports `reason`.
    fn report_bad_message(&self, reason: &str);
}

/// `on_device_translation::FileOperationProxyImpl`.
///
/// The C++ keeps a `SequencedTaskRunner` that none of its methods use, so it
/// is not kept here.
pub struct FileOperationProxyImpl<R: BadMessageReporter> {
    package_paths: Vec<PathBuf>,
    reporter: R,
}

impl<R: BadMessageReporter> FileOperationProxyImpl<R> {
    /// `FileOperationProxyImpl(task_runner, package_paths)`.
    pub fn new(package_paths: Vec<PathBuf>, reporter: R) -> FileOperationProxyImpl<R> {
        FileOperationProxyImpl {
            package_paths,
            reporter,
        }
    }

    /// `FileExists`: calls `callback(exists, is_directory)`.
    pub fn file_exists(
        &self,
        package_index: u32,
        relative_path: &Path,
        callback: impl FnOnce(bool, bool),
    ) {
        let Some(file_path) = self.get_file_path(package_index, relative_path) else {
            // The service is likely compromised, so the message is reported.
            self.reporter
                .report_bad_message("Invalid `path` was passed.");
            callback(false, false);
            return;
        };
        if !file_path.exists() {
            // File doesn't exist.
            callback(false, false);
            return;
        }
        callback(true, file_path.is_dir());
    }

    /// `Open`: calls `callback` with the file if it exists and is not a
    /// directory, and with `None` otherwise.
    pub fn open(
        &self,
        package_index: u32,
        relative_path: &Path,
        callback: impl FnOnce(Option<File>),
    ) {
        let Some(file_path) = self.get_file_path(package_index, relative_path) else {
            self.reporter
                .report_bad_message("Invalid `path` was passed.");
            callback(None);
            return;
        };
        // Sends a file only if it exists and is not a directory.
        let file = if file_path.exists() && !file_path.is_dir() {
            File::open(&file_path).ok()
        } else {
            None
        };
        callback(file);
    }

    /// `GetFilePath`: the path of `relative_path` in package `package_index`,
    /// or `None` (the empty path in C++) if the index is not a package or the
    /// relative path is absolute or refers to a parent directory.
    fn get_file_path(&self, package_index: u32, relative_path: &Path) -> Option<PathBuf> {
        let package_path = self
            .package_paths
            .get(usize::try_from(package_index).ok()?)?;
        if relative_path.is_absolute()
            || relative_path
                .components()
                .any(|component| component == Component::ParentDir)
        {
            return None;
        }
        Some(package_path.join(relative_path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::io::Read;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Records the bad messages that were reported.
    #[derive(Default)]
    struct RecordingReporter {
        messages: RefCell<Vec<String>>,
    }

    impl BadMessageReporter for &RecordingReporter {
        fn report_bad_message(&self, reason: &str) {
            self.messages.borrow_mut().push(reason.to_string());
        }
    }

    /// A directory with files, removed when dropped.
    struct DataDir {
        path: PathBuf,
    }

    impl DataDir {
        fn new(files: &[(&str, &str)]) -> DataDir {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "file-operation-proxy-test-{}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("the test directory is created");
            for (name, content) in files {
                let file_path = path.join(name);
                if let Some(parent) = file_path.parent() {
                    std::fs::create_dir_all(parent).expect("the parent is created");
                }
                std::fs::write(&file_path, content).expect("the test file is written");
            }
            DataDir { path }
        }
    }

    impl Drop for DataDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn file_exists_result(
        proxy: &FileOperationProxyImpl<&RecordingReporter>,
        index: u32,
        path: &str,
    ) -> (bool, bool) {
        let mut result = None;
        proxy.file_exists(index, Path::new(path), |exists, is_directory| {
            result = Some((exists, is_directory));
        });
        result.expect("the callback runs")
    }

    fn open_result(
        proxy: &FileOperationProxyImpl<&RecordingReporter>,
        index: u32,
        path: &str,
    ) -> Option<String> {
        let mut result = None;
        proxy.open(index, Path::new(path), |file| {
            result = Some(file);
        });
        let file = result.expect("the callback runs");
        file.map(|mut file| {
            let mut content = String::new();
            file.read_to_string(&mut content).expect("the file is read");
            content
        })
    }

    fn proxy_for<'a>(
        dirs: &[&DataDir],
        reporter: &'a RecordingReporter,
    ) -> FileOperationProxyImpl<&'a RecordingReporter> {
        FileOperationProxyImpl::new(dirs.iter().map(|d| d.path.clone()).collect(), reporter)
    }

    #[test]
    fn file_exists_existing_file() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(file_exists_result(&proxy, 0, "filename"), (true, false));
        assert!(reporter.messages.borrow().is_empty());
    }

    #[test]
    fn file_exists_existing_directory() {
        let dir = DataDir::new(&[("foo/bar", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(file_exists_result(&proxy, 0, "foo"), (true, true));
    }

    #[test]
    fn file_exists_not_existing_file() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(file_exists_result(&proxy, 0, "not_exists"), (false, false));
    }

    #[test]
    fn file_exists_multiple_packages() {
        let dir1 = DataDir::new(&[("filename1", "test1"), ("dir1/file1", "data1")]);
        let dir2 = DataDir::new(&[("filename2", "test2"), ("dir2/file2", "data2")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir1, &dir2], &reporter);
        assert_eq!(file_exists_result(&proxy, 0, "filename1"), (true, false));
        assert_eq!(file_exists_result(&proxy, 0, "dir1"), (true, true));
        assert_eq!(file_exists_result(&proxy, 0, "dir1/file1"), (true, false));
        assert_eq!(file_exists_result(&proxy, 1, "filename2"), (true, false));
        assert_eq!(file_exists_result(&proxy, 1, "dir2"), (true, true));
        assert_eq!(file_exists_result(&proxy, 1, "dir2/file2"), (true, false));
        // Files of the other package are not found.
        assert_eq!(file_exists_result(&proxy, 0, "filename2"), (false, false));
        assert_eq!(file_exists_result(&proxy, 0, "dir2"), (false, false));
        assert_eq!(file_exists_result(&proxy, 0, "dir2/file2"), (false, false));
        assert!(reporter.messages.borrow().is_empty());
    }

    #[test]
    fn file_exists_invalid_package_index() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(file_exists_result(&proxy, 1, "filename"), (false, false));
        assert_eq!(reporter.messages.borrow().len(), 1);
    }

    #[test]
    fn file_exists_unexpected_absolute_path() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(file_exists_result(&proxy, 0, "/filename"), (false, false));
        assert_eq!(reporter.messages.borrow().len(), 1);
    }

    #[test]
    fn file_exists_unexpected_references_parent_path() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(file_exists_result(&proxy, 0, "../filename"), (false, false));
        assert_eq!(reporter.messages.borrow().len(), 1);
    }

    #[test]
    fn open_file() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(open_result(&proxy, 0, "filename").as_deref(), Some("test"));
    }

    #[test]
    fn open_non_existing_file() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(open_result(&proxy, 0, "not_exists"), None);
    }

    #[test]
    fn open_multiple_packages() {
        let dir1 = DataDir::new(&[("filename1", "test1"), ("dir1/file1", "data1")]);
        let dir2 = DataDir::new(&[("filename2", "test2"), ("dir2/file2", "data2")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir1, &dir2], &reporter);
        assert_eq!(
            open_result(&proxy, 0, "filename1").as_deref(),
            Some("test1")
        );
        assert_eq!(
            open_result(&proxy, 0, "dir1/file1").as_deref(),
            Some("data1")
        );
        assert_eq!(open_result(&proxy, 0, "dir1"), None);
        assert_eq!(
            open_result(&proxy, 1, "filename2").as_deref(),
            Some("test2")
        );
        assert_eq!(
            open_result(&proxy, 1, "dir2/file2").as_deref(),
            Some("data2")
        );
        assert_eq!(open_result(&proxy, 1, "dir2"), None);
        assert_eq!(open_result(&proxy, 0, "filename2"), None);
        assert_eq!(open_result(&proxy, 0, "dir2"), None);
        assert_eq!(open_result(&proxy, 0, "dir2/file2"), None);
        assert!(reporter.messages.borrow().is_empty());
    }

    #[test]
    fn open_invalid_package_index() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(open_result(&proxy, 1, "filename"), None);
        assert_eq!(reporter.messages.borrow().len(), 1);
    }

    #[test]
    fn open_unexpected_absolute_path() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(open_result(&proxy, 0, "/filename"), None);
        assert_eq!(reporter.messages.borrow().len(), 1);
    }

    #[test]
    fn open_unexpected_references_parent_path() {
        let dir = DataDir::new(&[("filename", "test")]);
        let reporter = RecordingReporter::default();
        let proxy = proxy_for(&[&dir], &reporter);
        assert_eq!(open_result(&proxy, 0, "../filename"), None);
        assert_eq!(reporter.messages.borrow().len(), 1);
    }
}
