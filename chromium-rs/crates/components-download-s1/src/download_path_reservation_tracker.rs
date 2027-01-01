// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/common/download_path_reservation_tracker.h`.
//!
//! The header declares the static methods of `DownloadPathReservationTracker`,
//! and their implementation is not in this slice. They are the associated
//! functions of the trait [`DownloadPathReservationTracker`], which the
//! implementation supplies. The `DownloadItem` class is not ported either, so
//! the trait takes it as an associated type.

use std::path::Path;

/// `PathValidationResult`. The C++ `COUNT` value is not a variant.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathValidationResult {
    Success = 0,
    PathNotWritable = 1,
    NameTooLong = 2,
    Conflict = 3,
    SameAsSource = 4,
    /// There was a conflict, but it was successfully resolved via
    /// uniquification. This should typically be treated like a success, except
    /// when the user must decide to keep the uniquified file or cancel the
    /// download.
    SuccessResolvedConflict = 5,
}

/// `IsPathValidationSuccessful()`.
pub fn is_path_validation_successful(result: PathValidationResult) -> bool {
    result == PathValidationResult::Success
        || result == PathValidationResult::SuccessResolvedConflict
}

/// `DownloadPathReservationTracker::kMaxUniqueFiles`: the largest index for the
/// uniquification suffix that is tried while attempting to come up with a
/// unique path.
pub const MAX_UNIQUE_FILES: i32 = 100;

/// `DownloadPathReservationTracker::FilenameConflictAction`. The C++ enum is
/// unscoped, and its values are named here the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilenameConflictAction {
    Uniquify,
    Overwrite,
    Prompt,
}

/// `DownloadPathReservationTracker::ReservedPathCallback`. `target_path` is the
/// target path for the download. If `result` is `Success` or
/// `SuccessResolvedConflict` then the requested target path was writeable, and
/// `target_path` was verified as unique if uniqueness was required.
pub type ReservedPathCallback = Box<dyn FnOnce(PathValidationResult, &Path)>;

/// `DownloadPathReservationTracker::CheckDownloadPathCallback`: whether the
/// file exists.
pub type CheckDownloadPathCallback = Box<dyn FnOnce(bool)>;

/// The static interface of `DownloadPathReservationTracker`.
///
/// `get_reserved_path` reserves a path for `download_item`, and calls
/// `callback` on the task runner of `get_task_runner`. `containment_directory`
/// is empty when the C++ default argument is used, and then
/// `default_download_path` is the containment directory.
pub trait DownloadPathReservationTracker {
    /// `download::DownloadItem`, which is not ported in this slice.
    type DownloadItem;
    /// `base::SequencedTaskRunner`.
    type TaskRunner;

    /// `DownloadPathReservationTracker::GetReservedPath()`.
    #[allow(clippy::too_many_arguments)]
    fn get_reserved_path(
        download_item: &mut Self::DownloadItem,
        requested_target_path: &Path,
        default_download_path: &Path,
        fallback_directory: &Path,
        create_directory: bool,
        conflict_action: FilenameConflictAction,
        callback: ReservedPathCallback,
        containment_directory: &Path,
    );

    /// `IsPathInUseForTesting()`. It is called on the task runner of
    /// `get_task_runner`.
    fn is_path_in_use_for_testing(path: &Path) -> bool;

    /// `CheckDownloadPathForExistingDownload()`: whether another path
    /// reservation, separate from `download_item`, holds `target_path`.
    fn check_download_path_for_existing_download(
        target_path: &Path,
        download_item: &Self::DownloadItem,
        callback: CheckDownloadPathCallback,
    );

    /// `GetTaskRunner()`.
    fn get_task_runner() -> Self::TaskRunner;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successful_results() {
        assert!(is_path_validation_successful(PathValidationResult::Success));
        assert!(is_path_validation_successful(
            PathValidationResult::SuccessResolvedConflict
        ));
        assert!(!is_path_validation_successful(
            PathValidationResult::Conflict
        ));
        assert!(!is_path_validation_successful(
            PathValidationResult::PathNotWritable
        ));
        assert!(!is_path_validation_successful(
            PathValidationResult::NameTooLong
        ));
        assert!(!is_path_validation_successful(
            PathValidationResult::SameAsSource
        ));
        assert_eq!(MAX_UNIQUE_FILES, 100);
    }
}
