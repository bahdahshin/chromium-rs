// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/legacy_directory_deletion.h` and `.cc`.

use std::fs;
use std::path::Path;

/// Deletes the directory database files from the sync data folder to clean up
/// all files. The main purpose is to delete the legacy Directory files (sqlite)
/// but it also currently deletes the files corresponding to the modern
/// NigoriStorageImpl.
///
/// Only top level files are deleted. Child folders, which hold DataTypeStore
/// data, are kept. Nothing is done if `directory_path` is not a directory.
/// Errors are ignored, as in the C++ code, which only logs them.
pub fn delete_legacy_directory_files_and_nigori_storage(directory_path: &Path) {
    if !directory_path.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(directory_path) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // `FileEnumerator::FILES` skips folders.
        if path.is_dir() {
            continue;
        }
        let _ = fs::remove_file(path);
    }
}
