// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/breadcrumbs/core/breadcrumb_persistent_storage_util.h`
//! and `.cc`.

use std::path::{Path, PathBuf};
use std::thread;

use crate::reporting_file::delete_file_warn_if_failed;

/// The name of the breadcrumbs file (`kBreadcrumbsFile`).
const BREADCRUMBS_FILE: &str = "Breadcrumbs";

/// `GetBreadcrumbPersistentStorageFilePath`: the path to the file for storing
/// breadcrumbs within `storage_dir`.
pub fn get_breadcrumb_persistent_storage_file_path(storage_dir: &Path) -> PathBuf {
    storage_dir.join(BREADCRUMBS_FILE)
}

/// `DeleteBreadcrumbFiles`: deletes the breadcrumbs file in `storage_dir`.
///
/// The C++ posts the deletion to the thread pool with `BEST_EFFORT` priority,
/// so the deletion runs on a background thread, which this function does not
/// wait for.
pub fn delete_breadcrumb_files(storage_dir: &Path) {
    let path = get_breadcrumb_persistent_storage_file_path(storage_dir);
    // The result is ignored, as the C++ ignores the result of the posted task.
    let _ = thread::spawn(move || {
        let _ = delete_file_warn_if_failed(&path);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_path_is_the_breadcrumbs_file_in_the_directory() {
        let storage_dir = Path::new("/some/dir");
        assert_eq!(
            PathBuf::from("/some/dir/Breadcrumbs"),
            get_breadcrumb_persistent_storage_file_path(storage_dir)
        );
    }
}
