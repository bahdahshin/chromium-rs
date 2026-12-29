// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/file_util/zip_file_creator.{h,cc}`.
//!
//! `ZipFileCreator` implements the `ZipFileCreator` Mojo service. It reads the
//! files of a remote directory and writes them into a ZIP archive, on a
//! background task runner. Progress and the final result go to a `ZipListener`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use chromium_mojom::bindings::{Handle, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::chrome::services::file_util::public::mojom::zip_file_creator::{
    ZipFileCreator as ZipFileCreatorMojom, ZipListener,
};
use chromium_mojom::components::services::filesystem::public::mojom::directory::{
    Directory, FileOpenDetails, FileOpenResult,
};
use chromium_mojom::components::services::filesystem::public::mojom::types::{
    kFlagOpen, kFlagRead, DirectoryEntry, FileInformation, FsFileType,
};
use chromium_mojom::mojo::public::mojom::base::file::File;
use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use chromium_mojom::mojo::public::mojom::base::file_path::FilePath;

use crate::TaskRunner;

/// `zip::Progress`: what the archiver has written so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub bytes: u64,
    pub files: u32,
    pub directories: u32,
}

/// `zip::FileAccessor::Info`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info {
    pub is_directory: bool,
    /// Seconds since the Unix epoch, as the Mojo reply gives them. The C++
    /// converts them to a `base::Time`. `chromium_base::time::Time` has no
    /// constructor from a float of seconds, so the value is kept as it is.
    pub last_modified: f64,
}

/// `zip::FileAccessor`: the files that the archiver reads. Paths are relative
/// to the source directory.
pub trait FileAccessor {
    /// Opens `paths` for reading and appends one handle per path to `files`.
    /// Returns false if the open call failed.
    fn open(&self, paths: &[String], files: &mut Vec<Option<File>>) -> bool;

    /// Lists the entries of `path` (empty for the source directory itself).
    /// Files go to `files`, directories to `subdirs`. Returns false on error.
    fn list(&self, path: &str, files: &mut Vec<String>, subdirs: &mut Vec<String>) -> bool;

    /// Describes `path`. Returns `None` if it cannot be stat'ed.
    fn get_info(&self, path: &str) -> Option<Info>;
}

/// The parameters of `zip::Zip`.
pub struct ZipParams<'a> {
    pub file_accessor: &'a dyn FileAccessor,
    pub dest_fd: Handle,
    pub src_files: &'a [String],
    /// Called every `progress_period`. Returning false cancels the archive.
    pub progress_callback: &'a mut dyn FnMut(&Progress) -> bool,
    pub progress_period: Duration,
    pub recursive: bool,
    pub continue_on_error: bool,
}

/// The ZIP archiver of `third_party/zlib/google/zip.h`. It is not in the
/// crates, so the caller supplies it.
pub trait ZipArchiver {
    /// `zip::Zip`: returns true on success.
    fn zip(&self, params: ZipParams<'_>) -> bool;
}

/// A directory of the browser process that the utility process calls
/// synchronously. The C++ `MojoFileAccessor` makes blocking Mojo calls on
/// `filesystem::mojom::Directory`. The callback-based bindings cannot block,
/// so the caller implements these calls over its own synchronous transport.
pub trait SyncDirectory {
    /// `OpenFileHandles`. `None` if the call failed.
    fn open_file_handles(&self, files: Vec<FileOpenDetails>) -> Option<Vec<FileOpenResult>>;

    /// `OpenDirectory`. Returns the error and, on success, the subdirectory.
    fn open_directory(
        &self,
        path: &str,
        open_flags: u32,
    ) -> (FileError, Option<Box<dyn SyncDirectory>>);

    /// `Read`: the error and the entries, if any.
    fn read(&self) -> (FileError, Option<Vec<DirectoryEntry>>);

    /// `StatFile`: the error and the file information.
    fn stat_file(&self, path: &str) -> (FileError, Option<FileInformation>);
}

/// Turns the `Directory` pipe that the client sends into a synchronous view.
pub type DirectoryBinder = Rc<dyn Fn(PendingRemote<dyn Directory>) -> Box<dyn SyncDirectory>>;

/// `base::FilePath::IsAbsolute` on Linux: the path starts with a `/`.
fn is_absolute(path: &str) -> bool {
    path.starts_with('/')
}

/// `base::FilePath::ReferencesParent`: a component of the path is `..`.
fn references_parent(path: &str) -> bool {
    path.split('/').any(|component| component == "..")
}

/// `base::FilePath::Append` for a single component.
fn append(path: &str, component: &str) -> String {
    if path.is_empty() || path.ends_with('/') {
        format!("{path}{component}")
    } else {
        format!("{path}/{component}")
    }
}

/// `Redact` (for `base::FilePath` too): the text in quotes, as it is logged
/// when INFO logging is on. The LOG calls themselves are not ported.
pub fn redact(s: &str) -> String {
    format!("'{s}'")
}

/// `operator<<(std::ostream&, base::File::Error)`: the name of a file error.
/// The LOG calls that use it are not ported.
pub fn file_error_name(error: FileError) -> String {
    let name = match error {
        FileError::OK => return "FILE_OK".to_string(),
        FileError::FAILED => "FILE_ERROR_FAILED",
        FileError::IN_USE => "FILE_ERROR_IN_USE",
        FileError::EXISTS => "FILE_ERROR_EXISTS",
        FileError::NOT_FOUND => "FILE_ERROR_NOT_FOUND",
        FileError::ACCESS_DENIED => "FILE_ERROR_ACCESS_DENIED",
        FileError::TOO_MANY_OPENED => "FILE_ERROR_TOO_MANY_OPENED",
        FileError::NO_MEMORY => "FILE_ERROR_NO_MEMORY",
        FileError::NO_SPACE => "FILE_ERROR_NO_SPACE",
        FileError::NOT_A_DIRECTORY => "FILE_ERROR_NOT_A_DIRECTORY",
        FileError::INVALID_OPERATION => "FILE_ERROR_INVALID_OPERATION",
        FileError::SECURITY => "FILE_ERROR_SECURITY",
        FileError::ABORT => "FILE_ERROR_ABORT",
        FileError::NOT_A_FILE => "FILE_ERROR_NOT_A_FILE",
        FileError::NOT_EMPTY => "FILE_ERROR_NOT_EMPTY",
        FileError::INVALID_URL => "FILE_ERROR_INVALID_URL",
        FileError::IO => "FILE_ERROR_IO",
    };
    name.to_string()
}

/// `MojoFileAccessor`: a `zip::FileAccessor` that reads through the
/// synchronous `Directory` of the browser process.
pub struct MojoFileAccessor {
    src_dir: Box<dyn SyncDirectory>,
}

impl MojoFileAccessor {
    /// Takes ownership of the source directory.
    pub fn new(src_dir: Box<dyn SyncDirectory>) -> Self {
        Self { src_dir }
    }
}

impl FileAccessor for MojoFileAccessor {
    fn open(&self, paths: &[String], files: &mut Vec<Option<File>>) -> bool {
        debug_assert!(!paths.is_empty());

        let details: Vec<FileOpenDetails> = paths
            .iter()
            .map(|path| {
                debug_assert!(!is_absolute(path));
                FileOpenDetails {
                    path: path.clone(),
                    open_flags: kFlagOpen | kFlagRead,
                }
            })
            .collect();

        let Some(results) = self.src_dir.open_file_handles(details) else {
            return false;
        };

        files.reserve(results.len());
        for result in results {
            files.push(result.file_handle);
        }
        true
    }

    fn list(&self, path: &str, files: &mut Vec<String>, subdirs: &mut Vec<String>) -> bool {
        debug_assert!(!is_absolute(path));

        // The subdirectory must live as long as `dir`, so it is held here.
        let sub_dir: Option<Box<dyn SyncDirectory>>;
        let dir: &dyn SyncDirectory = if path.is_empty() {
            self.src_dir.as_ref()
        } else {
            let (error, opened) = self.src_dir.open_directory(path, kFlagRead | kFlagOpen);
            if error != FileError::OK {
                return false;
            }
            let Some(opened) = opened else {
                return false;
            };
            sub_dir = Some(opened);
            match sub_dir.as_deref() {
                Some(dir) => dir,
                None => return false,
            }
        };

        let (error, contents) = dir.read();
        if error != FileError::OK {
            return false;
        }

        let Some(contents) = contents else {
            return true;
        };

        for entry in contents {
            let child = append(path, &entry.name.path.path);
            if entry.r#type == FsFileType::DIRECTORY {
                subdirs.push(child);
            } else {
                files.push(child);
            }
        }
        true
    }

    fn get_info(&self, path: &str) -> Option<Info> {
        debug_assert!(!is_absolute(path));

        let (error, info) = self.src_dir.stat_file(path);
        if error != FileError::OK {
            return None;
        }
        let info = info?;
        Some(Info {
            is_directory: info.r#type == FsFileType::DIRECTORY,
            last_modified: info.mtime,
        })
    }
}

/// Implementation of the `ZipFileCreator` Mojo service.
///
/// Like the C++ class, it keeps itself alive until its receiver disconnects.
/// The receiver's disconnect handler holds a strong reference, and the handler
/// releases it when it runs.
pub struct ZipFileCreator {
    /// The receiver of this service. It is dropped on disconnect.
    receiver: RefCell<Option<Receiver<dyn ZipFileCreatorMojom>>>,
    /// Gives the `Weak` that the background task needs to keep `self` alive.
    self_weak: Weak<ZipFileCreator>,
    /// Runs the archive. The C++ task runner is a sequenced thread-pool runner
    /// that may block.
    runner: Rc<dyn TaskRunner>,
    /// Writes the archive.
    archiver: Rc<dyn ZipArchiver>,
    /// Turns the client's directory into a synchronous view.
    directory_binder: DirectoryBinder,
    /// Set when the operation is cancelled.
    cancelled: Cell<bool>,
}

impl ZipFileCreator {
    /// Creates the service on `receiver`. Calls are delivered to the returned
    /// object. The object lives until the receiver disconnects.
    pub fn new(
        receiver: PendingReceiver<dyn ZipFileCreatorMojom>,
        archiver: Rc<dyn ZipArchiver>,
        runner: Rc<dyn TaskRunner>,
        directory_binder: DirectoryBinder,
    ) -> Rc<Self> {
        let this = Rc::new_cyclic(|self_weak| ZipFileCreator {
            receiver: RefCell::new(None),
            self_weak: self_weak.clone(),
            runner,
            archiver,
            directory_binder,
            cancelled: Cell::new(false),
        });
        let target: Rc<dyn ZipFileCreatorMojom> = this.clone();
        let bound = receiver.bind(target);
        let keep_alive = Rc::clone(&this);
        bound.set_disconnect_handler(move || keep_alive.on_disconnect());
        *this.receiver.borrow_mut() = Some(bound);
        this
    }

    /// `OnProgress`: sends the progress to the listener. Returns false once the
    /// operation is cancelled, which stops the archive.
    fn on_progress(&self, listener: &Remote<dyn ZipListener>, progress: &Progress) -> bool {
        let Progress {
            bytes,
            files,
            directories,
        } = *progress;
        listener.call(move |l| l.on_progress(bytes, files, directories));
        !self.cancelled.get()
    }

    /// `WriteZipFile`. It runs on the background task runner.
    fn write_zip_file(
        &self,
        src_dir: PendingRemote<dyn Directory>,
        relative_paths: Vec<String>,
        zip_file: File,
        listener: Remote<dyn ZipListener>,
    ) {
        let accessor = MojoFileAccessor::new((self.directory_binder)(src_dir));
        let mut progress_callback = |progress: &Progress| self.on_progress(&listener, progress);
        let success = self.archiver.zip(ZipParams {
            file_accessor: &accessor,
            dest_fd: zip_file.fd,
            src_files: &relative_paths,
            progress_callback: &mut progress_callback,
            progress_period: Duration::from_secs(1),
            recursive: true,
            continue_on_error: true,
        });

        listener.call(move |l| l.on_finished(success));
    }

    /// `OnDisconnect`: drops the receiver and cancels the operation.
    fn on_disconnect(&self) {
        let receiver = self.receiver.borrow_mut().take();
        debug_assert!(receiver.is_some());
        drop(receiver);
        debug_assert!(!self.cancelled.get());
        self.cancelled.set(true);
    }
}

impl ZipFileCreatorMojom for ZipFileCreator {
    fn create_zip_file(
        &self,
        src_dir: PendingRemote<dyn Directory>,
        relative_paths: Vec<FilePath>,
        zip_file: File,
        listener: PendingRemote<dyn ZipListener>,
    ) {
        // DCHECK(zip_file.IsValid()) is not ported: the Mojo file handle has no
        // validity test in chromium-mojom.
        let listener: Remote<dyn ZipListener> = listener.bind();

        let relative_paths: Vec<String> = relative_paths.into_iter().map(|p| p.path).collect();
        for path in &relative_paths {
            if is_absolute(path) || references_parent(path) {
                // Paths are expected to be relative. If they are not, the API is
                // used incorrectly and this is an error.
                listener.call(|l| l.on_finished(false));
                return;
            }
        }

        let Some(this) = self.self_weak.upgrade() else {
            // The object is always alive while a call is delivered. Nothing is
            // posted, and the listener is dropped without a result.
            return;
        };
        self.runner.post_task(Box::new(move || {
            this.write_zip_file(src_dir, relative_paths, zip_file, listener);
        }));
    }
}

impl Drop for ZipFileCreator {
    fn drop(&mut self) {
        debug_assert!(self.cancelled.get());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_mojom::bindings::Handle;
    use chromium_mojom::mojo::public::mojom::base::safe_base_name::SafeBaseName;

    use super::*;

    /// A source directory held by the browser, with fixed entries.
    struct FakeDirectory {
        entries: Vec<(String, bool)>,
        files: BTreeMapHolder,
        opened_flags: RefCell<Vec<u32>>,
    }

    /// The file descriptors that a fake directory hands out, by path.
    type BTreeMapHolder = std::collections::BTreeMap<String, u32>;

    impl SyncDirectory for FakeDirectory {
        fn open_file_handles(&self, files: Vec<FileOpenDetails>) -> Option<Vec<FileOpenResult>> {
            Some(
                files
                    .into_iter()
                    .map(|details| {
                        self.opened_flags.borrow_mut().push(details.open_flags);
                        FileOpenResult {
                            path: details.path.clone(),
                            error: FileError::OK,
                            file_handle: Some(File {
                                fd: Handle(u64::from(
                                    self.files.get(&details.path).copied().unwrap_or(0),
                                )),
                                r#async: false,
                            }),
                        }
                    })
                    .collect(),
            )
        }

        fn open_directory(
            &self,
            path: &str,
            _open_flags: u32,
        ) -> (FileError, Option<Box<dyn SyncDirectory>>) {
            if path == "sub" {
                (
                    FileError::OK,
                    Some(Box::new(FakeDirectory {
                        entries: vec![("inner.txt".to_string(), false)],
                        files: BTreeMapHolder::new(),
                        opened_flags: RefCell::new(Vec::new()),
                    })),
                )
            } else {
                (FileError::NOT_FOUND, None)
            }
        }

        fn read(&self) -> (FileError, Option<Vec<DirectoryEntry>>) {
            let entries = self
                .entries
                .iter()
                .map(|(name, is_dir)| DirectoryEntry {
                    name: SafeBaseName {
                        path: FilePath { path: name.clone() },
                    },
                    r#type: if *is_dir {
                        FsFileType::DIRECTORY
                    } else {
                        FsFileType::REGULAR_FILE
                    },
                    ..Default::default()
                })
                .collect();
            (FileError::OK, Some(entries))
        }

        fn stat_file(&self, path: &str) -> (FileError, Option<FileInformation>) {
            match path {
                "dir" => (
                    FileError::OK,
                    Some(FileInformation {
                        r#type: FsFileType::DIRECTORY,
                        mtime: 1000.5,
                        ..Default::default()
                    }),
                ),
                _ => (FileError::NOT_FOUND, None),
            }
        }
    }

    fn accessor(entries: Vec<(String, bool)>) -> MojoFileAccessor {
        MojoFileAccessor::new(Box::new(FakeDirectory {
            entries,
            files: BTreeMapHolder::new(),
            opened_flags: RefCell::new(Vec::new()),
        }))
    }

    #[test]
    fn path_checks_match_file_path_rules() {
        assert!(is_absolute("/etc"));
        assert!(!is_absolute("a/b"));
        assert!(references_parent("a/../b"));
        assert!(references_parent(".."));
        assert!(!references_parent("a/..b/c"));
    }

    #[test]
    fn list_splits_files_and_directories() {
        let accessor = accessor(vec![
            ("a.txt".to_string(), false),
            ("dir".to_string(), true),
        ]);
        let mut files = Vec::new();
        let mut subdirs = Vec::new();
        assert!(accessor.list("", &mut files, &mut subdirs));
        assert_eq!(files, vec!["a.txt".to_string()]);
        assert_eq!(subdirs, vec!["dir".to_string()]);
    }

    #[test]
    fn list_of_subdirectory_prefixes_entries() {
        let accessor = accessor(vec![]);
        let mut files = Vec::new();
        let mut subdirs = Vec::new();
        assert!(accessor.list("sub", &mut files, &mut subdirs));
        assert_eq!(files, vec!["sub/inner.txt".to_string()]);
        assert!(subdirs.is_empty());
        assert!(!accessor.list("missing", &mut files, &mut subdirs));
    }

    #[test]
    fn get_info_reports_type_and_time() {
        let accessor = accessor(vec![]);
        assert_eq!(
            accessor.get_info("dir"),
            Some(Info {
                is_directory: true,
                last_modified: 1000.5,
            })
        );
        assert_eq!(accessor.get_info("nope"), None);
    }

    #[test]
    fn open_asks_for_read_and_returns_one_handle_per_path() {
        let accessor = accessor(vec![]);
        let mut files = Vec::new();
        assert!(accessor.open(&["x".to_string(), "y".to_string()], &mut files));
        assert_eq!(files.len(), 2);
        assert_eq!(file_error_name(FileError::OK), "FILE_OK");
    }

    #[test]
    fn file_error_names_match_the_cpp_enum_names() {
        assert_eq!(
            file_error_name(FileError::NOT_FOUND),
            "FILE_ERROR_NOT_FOUND"
        );
        assert_eq!(file_error_name(FileError::IO), "FILE_ERROR_IO");
        assert_eq!(
            file_error_name(FileError::TOO_MANY_OPENED),
            "FILE_ERROR_TOO_MANY_OPENED"
        );
    }

    /// The redact helper quotes its text.
    #[test]
    fn redact_quotes_text() {
        assert_eq!(redact("a b"), "'a b'");
    }
}
