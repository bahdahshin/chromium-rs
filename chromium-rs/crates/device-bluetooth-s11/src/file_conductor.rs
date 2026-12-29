// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/installer/util/file_conductor.{h,cc}`.
//!
//! The C++ calls the Win32 file API directly. Here those calls go through the
//! [`FileSystem`] trait, and the logic of the conductor is ported on top of it.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use crate::file_system::{FileSystem, FsError, FILE_ATTRIBUTE_READONLY, INVALID_FILE_ATTRIBUTES};

/// `kFileSystemAttempts`.
const FILE_SYSTEM_ATTEMPTS: u32 = 3;

/// The result of one attempt, as `OperationResult` in the C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OperationResult {
    Succeeded,
    PersistentFailure(FsError),
    TransientFailure(FsError),
}

/// `RetryOnFailure`. Returns the error of the last attempt, which is what
/// `::GetLastError()` reports after the C++ call.
fn retry_on_failure<FS: FileSystem>(
    fs: &FS,
    mut operation: impl FnMut() -> OperationResult,
) -> Result<(), FsError> {
    let mut last_error = FsError::Other(0);
    for i in 0..FILE_SYSTEM_ATTEMPTS {
        match operation() {
            OperationResult::Succeeded => return Ok(()),
            OperationResult::PersistentFailure(error) => return Err(error),
            OperationResult::TransientFailure(error) => {
                last_error = error;
                if i != FILE_SYSTEM_ATTEMPTS - 1 {
                    fs.sleep(Duration::from_millis(100));
                }
            }
        }
    }
    Err(last_error)
}

fn is_not_found(error: FsError) -> bool {
    matches!(error, FsError::FileNotFound | FsError::PathNotFound)
}

/// `CreateDirectoryWithRetry`.
fn create_directory_with_retry<FS: FileSystem>(fs: &FS, path: &Path) -> Result<(), FsError> {
    retry_on_failure(fs, || match fs.create_directory(path) {
        Ok(()) => OperationResult::Succeeded,
        Err(error) => OperationResult::TransientFailure(error),
    })
}

/// `RemoveDirectoryWithRetry`.
fn remove_directory_with_retry<FS: FileSystem>(fs: &FS, path: &Path) -> Result<(), FsError> {
    retry_on_failure(fs, || match fs.remove_directory(path) {
        Ok(()) => OperationResult::Succeeded,
        Err(error) => OperationResult::TransientFailure(error),
    })
}

/// `MoveFileWithRetry`.
fn move_file_with_retry<FS: FileSystem>(
    fs: &FS,
    source: &Path,
    destination: &Path,
) -> Result<(), FsError> {
    retry_on_failure(fs, || match fs.move_file_ex(source, destination) {
        Ok(()) => OperationResult::Succeeded,
        Err(error) => OperationResult::TransientFailure(error),
    })
}

/// `CopyFileWithRetry`.
fn copy_file_with_retry<FS: FileSystem>(
    fs: &FS,
    source: &Path,
    destination: &Path,
) -> Result<(), FsError> {
    retry_on_failure(fs, || match fs.copy_file(source, destination) {
        Ok(()) => OperationResult::Succeeded,
        Err(error) if is_not_found(error) => OperationResult::PersistentFailure(error),
        Err(error) => OperationResult::TransientFailure(error),
    })
}

/// `DeleteFileWithRetry`. A read-only file is made writable and deleted again.
fn delete_file_with_retry<FS: FileSystem>(fs: &FS, path: &Path) -> Result<(), FsError> {
    retry_on_failure(fs, || {
        let error = match fs.delete_file(path) {
            Ok(()) => return OperationResult::Succeeded,
            Err(error) => error,
        };
        if is_not_found(error) {
            return OperationResult::PersistentFailure(error);
        }
        if error != FsError::AccessDenied {
            return OperationResult::TransientFailure(error);
        }
        // Deletion might have failed because the read-only attribute is set.
        // Try to clear it and delete again.
        let attributes = fs.get_file_attributes(path);
        if attributes == INVALID_FILE_ATTRIBUTES || (attributes & FILE_ATTRIBUTE_READONLY) == 0 {
            // Failed to get attributes or not read-only. Report the original
            // error.
            return OperationResult::TransientFailure(error);
        }
        if let Err(set_error) = fs.set_file_attributes(path, attributes & !FILE_ATTRIBUTE_READONLY)
        {
            // The failure to clear the read-only attribute is the error to
            // report.
            return OperationResult::TransientFailure(set_error);
        }
        // Try to delete again now that the read-only attribute has been cleared.
        match fs.delete_file(path) {
            Ok(()) => OperationResult::Succeeded,
            Err(error) => OperationResult::TransientFailure(error),
        }
    })
}

/// `FileConductor::MoveResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MoveResult {
    Succeeded,
    NoSource,
    Failed,
}

/// `FileConductor::ProcessDirectoryResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProcessDirectoryResult {
    Succeeded,
    CantEnumerate,
    Failed,
}

/// The operation that `ProcessDirectory` runs on each entry. The C++ passes a
/// lambda; here the choice is an enum, so that the conductor can be `&mut`.
#[derive(Clone, Copy, Debug)]
enum EntryOperation {
    RobustMove { lenient_deletion: bool },
    CopyAndDelete { lenient_deletion: bool },
    RobustCopy,
}

/// The state that `Undo` reverses. `std::variant` in the C++.
#[derive(Clone, Debug, PartialEq, Eq)]
enum UndoItem {
    Moved {
        source: PathBuf,
        destination: PathBuf,
    },
    Created {
        directory: PathBuf,
    },
    Removed {
        directory: PathBuf,
    },
    Copied {
        destination: PathBuf,
    },
    CopiedAndDeleted {
        source: PathBuf,
        destination: PathBuf,
    },
}

/// `installer::FileConductor`.
pub struct FileConductor<FS: FileSystem> {
    fs: FS,
    backup: PathBuf,
    /// The undo stack. `std::stack` top is the last element.
    undo_items: Vec<UndoItem>,
    /// The cleanup stack, holding paths that will be deleted during the
    /// cleanup phase at destruction. The top is the last element.
    cleanup_paths: Vec<PathBuf>,
}

/// The last component of `path`, as `FilePath::BaseName()`. A path that ends
/// in `..` keeps the `..`, as in C++, where `file_name()` would give nothing.
fn base_name(path: &Path) -> PathBuf {
    match path.components().next_back() {
        Some(Component::Normal(name)) => PathBuf::from(name),
        Some(Component::ParentDir) => PathBuf::from(".."),
        _ => PathBuf::new(),
    }
}

impl<FS: FileSystem> FileConductor<FS> {
    /// `FileConductor(backup)`. `backup` names a directory into which files and
    /// directories are placed during operation.
    pub fn new(fs: FS, backup: PathBuf) -> Self {
        Self {
            fs,
            backup,
            undo_items: Vec::new(),
            cleanup_paths: Vec::new(),
        }
    }

    /// `FileConductor::DeleteEntry`: deletes a file or directory, keeping it in
    /// the backup directory until the cleanup phase, for `Undo`.
    pub fn delete_entry(&mut self, path: &Path) -> bool {
        if !path.is_absolute() {
            return false;
        }
        // Proactively create a directory into which `path` will be moved.
        let backup_dir = self.create_backup_directory();
        if backup_dir.as_os_str().is_empty() {
            return false;
        }
        // Move `path` into the backup directory so that it will be deleted on
        // success (cleanup) but ready to be put back in case of `undo()`.
        let destination = backup_dir.join(base_name(path));
        match self.robust_move(path, &destination, false, true) {
            // `path` was moved, or did not exist. In the second case the
            // backup directory is deleted during cleanup.
            MoveResult::Succeeded | MoveResult::NoSource => true,
            // Some or all of `path` was not moved.
            MoveResult::Failed => false,
        }
    }

    /// `FileConductor::MoveEntry`: moves `source` to `destination`, failing if
    /// `destination` exists. `lenient_deletion` accepts a copy whose source
    /// could not be deleted.
    pub fn move_entry(
        &mut self,
        source: &Path,
        destination: &Path,
        lenient_deletion: bool,
    ) -> bool {
        if !source.is_absolute() || !destination.is_absolute() {
            return false;
        }
        self.robust_move(source, destination, lenient_deletion, false) == MoveResult::Succeeded
    }

    /// `FileConductor::CopyEntry`: copies `source` to `destination`, failing if
    /// `destination` exists.
    pub fn copy_entry(&mut self, source: &Path, destination: &Path) -> bool {
        if !source.is_absolute() || !destination.is_absolute() {
            return false;
        }
        self.robust_copy(source, destination)
    }

    /// `FileConductor::Undo`: makes a best-effort attempt to reverse all the
    /// operations, and does not clean up on destruction afterwards.
    pub fn undo(&mut self) {
        // Make a best-effort attempt to undo every operation; continuing in case
        // of any error along the way.
        while let Some(item) = self.undo_items.pop() {
            match item {
                UndoItem::Moved {
                    source,
                    destination,
                } => {
                    // A failure is logged in the C++, and the undo goes on.
                    let _ = move_file_with_retry(&self.fs, &destination, &source);
                }
                UndoItem::Created { directory } => {
                    let _ = remove_directory_with_retry(&self.fs, &directory);
                }
                UndoItem::Removed { directory } => {
                    let _ = self.fs.create_directory(&directory);
                }
                UndoItem::Copied { destination } => {
                    let _ = delete_file_with_retry(&self.fs, &destination);
                }
                UndoItem::CopiedAndDeleted {
                    source,
                    destination,
                } => {
                    if copy_file_with_retry(&self.fs, &destination, &source).is_ok() {
                        let _ = delete_file_with_retry(&self.fs, &destination);
                    }
                }
            }
        }
        // Do not clean up on destruction following undo.
        self.cleanup_paths.clear();
    }

    /// `FileConductor::CreateBackupDirectory`: returns the new directory, or an
    /// empty path on error. The directory is removed during cleanup.
    fn create_backup_directory(&mut self) -> PathBuf {
        let Some(this_backup) = self.fs.create_temporary_dir_in_dir(&self.backup) else {
            return PathBuf::new();
        };
        self.directory_created(this_backup.clone(), true);
        this_backup
    }

    /// `FileConductor::CreateDirectory`.
    fn create_directory(&mut self, path: &Path, cleanup: bool) -> bool {
        if create_directory_with_retry(&self.fs, path).is_err() {
            return false;
        }
        self.directory_created(path.to_path_buf(), cleanup);
        true
    }

    /// `FileConductor::RobustMove`.
    fn robust_move(
        &mut self,
        source: &Path,
        destination: &Path,
        lenient_deletion: bool,
        cleanup: bool,
    ) -> MoveResult {
        match move_file_with_retry(&self.fs, source, destination) {
            Ok(()) => {
                // It's possible that `MoveFileEx` copied a file but failed to
                // delete it.
                if !lenient_deletion {
                    // Only report success if `source` was/can be deleted.
                    match delete_file_with_retry(&self.fs, source) {
                        Ok(()) => {
                            self.entry_copied_and_deleted(source, destination, cleanup);
                            return MoveResult::Succeeded;
                        }
                        Err(error) if is_not_found(error) => {
                            self.entry_moved(source, destination, cleanup);
                            return MoveResult::Succeeded;
                        }
                        Err(_) => {
                            self.entry_copied(destination, cleanup);
                            return MoveResult::Failed;
                        }
                    }
                }
                // Otherwise, report success regardless of whether or not
                // `source` was deleted.
                if self.fs.path_exists(source) {
                    self.entry_copied(destination, cleanup);
                } else {
                    self.entry_moved(source, destination, cleanup);
                }
                MoveResult::Succeeded
            }
            Err(error) => {
                if is_not_found(error) {
                    return MoveResult::NoSource;
                }
                if error == FsError::AlreadyExists {
                    // It is a programmer error if `destination` exists. The
                    // filesystem is a shared resource, so this is not a CHECK.
                    return MoveResult::Failed;
                }
                // `source` cannot be moved if it is a simple file that is open
                // without `FILE_SHARE_DELETE`, `source` is a directory and
                // `destination` is on a different volume, or `source` is a
                // directory containing an open file. Assume that it names a
                // directory and move all of its contents, recursively.
                match self.process_directory(
                    source,
                    destination,
                    cleanup,
                    EntryOperation::RobustMove { lenient_deletion },
                ) {
                    ProcessDirectoryResult::Succeeded => {
                        // Delete the empty `source` directory now that
                        // everything within has been moved.
                        if remove_directory_with_retry(&self.fs, source).is_ok() {
                            self.directory_removed(source);
                        } else if !lenient_deletion {
                            return MoveResult::Failed;
                        }
                        MoveResult::Succeeded
                    }
                    ProcessDirectoryResult::CantEnumerate => {
                        // Perhaps `source` isn't a directory after all. Try to
                        // copy it to `destination` and delete it.
                        if self.copy_and_delete(source, destination, lenient_deletion, cleanup) {
                            MoveResult::Succeeded
                        } else {
                            MoveResult::Failed
                        }
                    }
                    ProcessDirectoryResult::Failed => MoveResult::Failed,
                }
            }
        }
    }

    /// `FileConductor::CopyAndDelete`.
    fn copy_and_delete(
        &mut self,
        source: &Path,
        destination: &Path,
        lenient_deletion: bool,
        cleanup: bool,
    ) -> bool {
        if copy_file_with_retry(&self.fs, source, destination).is_ok() {
            // `source` is positively a file rather than a directory here.
            if delete_file_with_retry(&self.fs, source).is_ok() {
                self.entry_copied_and_deleted(source, destination, cleanup);
                return true;
            }
            self.entry_copied(destination, cleanup);
            // Copied, but the source could not be deleted.
            return lenient_deletion;
        }
        // Else `source` might be a directory or this process might lack
        // permission to copy it. The C++ keeps the copy error for its log.
        // Recursively copy the contents of `source` to `destination`, deleting
        // each item as it goes and deleting `source` once it is empty.
        match self.process_directory(
            source,
            destination,
            cleanup,
            EntryOperation::CopyAndDelete { lenient_deletion },
        ) {
            ProcessDirectoryResult::Succeeded => {
                // Delete the empty `source` directory.
                if remove_directory_with_retry(&self.fs, source).is_ok() {
                    self.directory_removed(source);
                } else if !lenient_deletion {
                    return false;
                }
                true
            }
            // Perhaps `source` isn't a directory or the process has insufficient
            // permission to enumerate its contents.
            ProcessDirectoryResult::CantEnumerate => false,
            // Failed while recursing.
            ProcessDirectoryResult::Failed => false,
        }
    }

    /// `FileConductor::RobustCopy`.
    fn robust_copy(&mut self, source: &Path, destination: &Path) -> bool {
        match copy_file_with_retry(&self.fs, source, destination) {
            Ok(()) => {
                self.entry_copied(destination, false);
                true
            }
            // Nothing to copy if `source` does not exist.
            Err(error) if is_not_found(error) => false,
            Err(_) => {
                self.process_directory(source, destination, false, EntryOperation::RobustCopy)
                    == ProcessDirectoryResult::Succeeded
            }
        }
    }

    /// `FileConductor::ProcessDirectory`: runs `operation` on each entry of
    /// `source`, creating `destination` on demand.
    fn process_directory(
        &mut self,
        source: &Path,
        destination: &Path,
        cleanup: bool,
        operation: EntryOperation,
    ) -> ProcessDirectoryResult {
        // Process each file and directory in `source`, creating the destination
        // directory on demand.
        let mut destination_created = false;
        let mut enumeration_error = false;
        for entry in self.fs.enumerate(source) {
            let Ok(entry) = entry else {
                enumeration_error = true;
                break;
            };
            if !destination_created {
                // Create the target `destination` directory now that a first
                // item has been found.
                if !self.create_directory(destination, cleanup) {
                    return ProcessDirectoryResult::Failed;
                }
                destination_created = true;
            }
            let entry_destination = destination.join(base_name(&entry));
            let ok = match operation {
                EntryOperation::RobustMove { lenient_deletion } => {
                    self.robust_move(&entry, &entry_destination, lenient_deletion, cleanup)
                        != MoveResult::Failed
                }
                EntryOperation::CopyAndDelete { lenient_deletion } => {
                    self.copy_and_delete(&entry, &entry_destination, lenient_deletion, cleanup)
                }
                EntryOperation::RobustCopy => self.robust_copy(&entry, &entry_destination),
            };
            if !ok {
                return ProcessDirectoryResult::Failed;
            }
        }
        if enumeration_error {
            // Enumeration stopped prematurely due to an error. Before any item
            // was found, the error is from opening `source`, which likely means
            // that `source` is not a directory.
            if !destination_created {
                return ProcessDirectoryResult::CantEnumerate;
            }
            return ProcessDirectoryResult::Failed;
        }
        // `destination_created` is false if `source` was an empty directory.
        // Create the destination now to complete processing.
        if !destination_created && !self.create_directory(destination, cleanup) {
            return ProcessDirectoryResult::Failed;
        }
        ProcessDirectoryResult::Succeeded
    }

    /// `FileConductor::EntryMoved`.
    fn entry_moved(&mut self, source: &Path, destination: &Path, cleanup: bool) {
        self.undo_items.push(UndoItem::Moved {
            source: source.to_path_buf(),
            destination: destination.to_path_buf(),
        });
        if cleanup {
            self.cleanup_paths.push(destination.to_path_buf());
        }
    }

    /// `FileConductor::DirectoryCreated`.
    fn directory_created(&mut self, directory: PathBuf, cleanup: bool) {
        if cleanup {
            self.cleanup_paths.push(directory.clone());
        }
        self.undo_items.push(UndoItem::Created { directory });
    }

    /// `FileConductor::DirectoryRemoved`.
    fn directory_removed(&mut self, directory: &Path) {
        self.undo_items.push(UndoItem::Removed {
            directory: directory.to_path_buf(),
        });
    }

    /// `FileConductor::EntryCopied`.
    fn entry_copied(&mut self, destination: &Path, cleanup: bool) {
        self.undo_items.push(UndoItem::Copied {
            destination: destination.to_path_buf(),
        });
        if cleanup {
            self.cleanup_paths.push(destination.to_path_buf());
        }
    }

    /// `FileConductor::EntryCopiedAndDeleted`.
    fn entry_copied_and_deleted(&mut self, source: &Path, destination: &Path, cleanup: bool) {
        self.undo_items.push(UndoItem::CopiedAndDeleted {
            source: source.to_path_buf(),
            destination: destination.to_path_buf(),
        });
        if cleanup {
            self.cleanup_paths.push(destination.to_path_buf());
        }
    }
}

impl<FS: FileSystem> FileConductor<FS> {
    /// `FileConductor::Cleanup` (static): deletes `path` recursively. A
    /// failure is logged in the C++, and the cleanup goes on.
    fn cleanup(fs: &FS, path: &Path) {
        let _ = fs.delete_path_recursively(path);
    }
}

impl<FS: FileSystem> Drop for FileConductor<FS> {
    /// The destructor deletes what is in the backup directory, if `undo` was
    /// not called.
    fn drop(&mut self) {
        while let Some(path) = self.cleanup_paths.pop() {
            Self::cleanup(&self.fs, &path);
        }
    }
}

#[cfg(test)]
mod base_name_tests {
    use super::*;

    #[test]
    fn base_name_is_the_last_component_as_in_cpp() {
        assert_eq!(
            base_name(Path::new("/a/b/file.txt")),
            PathBuf::from("file.txt")
        );
        assert_eq!(base_name(Path::new("/a/dir")), PathBuf::from("dir"));
        assert_eq!(base_name(Path::new("/")), PathBuf::new());
        assert_eq!(base_name(Path::new("/a/..")), PathBuf::from(".."));
    }
}
