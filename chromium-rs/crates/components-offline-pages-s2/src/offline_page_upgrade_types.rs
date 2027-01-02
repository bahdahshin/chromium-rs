// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/model/offline_page_upgrade_types.h` and `.cc`.

use std::path::PathBuf;

/// `StartUpgradeStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartUpgradeStatus {
    Success,
    DbError,
    ItemMissing,
    FileMissing,
    NotEnoughStorage,
}

/// `StartUpgradeResult`. The digest is binary, so it is a `Vec<u8>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartUpgradeResult {
    pub status: StartUpgradeStatus,
    pub digest: Vec<u8>,
    pub file_path: PathBuf,
}

impl Default for StartUpgradeResult {
    /// `StartUpgradeResult()`: a database error with no digest and no path.
    fn default() -> Self {
        Self::from_status(StartUpgradeStatus::DbError)
    }
}

impl StartUpgradeResult {
    /// `explicit StartUpgradeResult(StartUpgradeStatus)`.
    pub fn from_status(status: StartUpgradeStatus) -> Self {
        Self {
            status,
            digest: Vec::new(),
            file_path: PathBuf::new(),
        }
    }

    /// `StartUpgradeResult(status, digest, file_path)`.
    pub fn new(status: StartUpgradeStatus, digest: Vec<u8>, file_path: PathBuf) -> Self {
        Self {
            status,
            digest,
            file_path,
        }
    }
}

/// `StartUpgradeCallback`.
pub type StartUpgradeCallback = Box<dyn FnOnce(StartUpgradeResult)>;

/// `CompleteUpgradeStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompleteUpgradeStatus {
    Success,
    DbError,
    ItemMissing,
    DigestVerificationFailed,
    TemporaryFileMissing,
    TargetFileNameInUse,
    RenamingFailed,
    DbErrorPostFileRename,
}

/// `CompleteUpgradeCallback`.
pub type CompleteUpgradeCallback = Box<dyn FnOnce(CompleteUpgradeStatus)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_result_is_a_database_error() {
        let result = StartUpgradeResult::default();
        assert_eq!(StartUpgradeStatus::DbError, result.status);
        assert!(result.digest.is_empty());
        assert_eq!(PathBuf::new(), result.file_path);
    }

    #[test]
    fn status_only_result_has_no_digest_or_path() {
        let result = StartUpgradeResult::from_status(StartUpgradeStatus::FileMissing);
        assert_eq!(StartUpgradeStatus::FileMissing, result.status);
        assert!(result.digest.is_empty());
        assert!(result.file_path.as_os_str().is_empty());
    }

    #[test]
    fn full_result_keeps_the_digest_bytes() {
        let digest = vec![0x00, 0xFF, 0x80];
        let result = StartUpgradeResult::new(
            StartUpgradeStatus::Success,
            digest.clone(),
            PathBuf::from("/archives/page.mhtml"),
        );
        assert_eq!(StartUpgradeStatus::Success, result.status);
        assert_eq!(digest, result.digest);
        assert_eq!(PathBuf::from("/archives/page.mhtml"), result.file_path);
    }

    #[test]
    fn moving_the_result_keeps_its_fields() {
        let result = StartUpgradeResult::new(
            StartUpgradeStatus::NotEnoughStorage,
            vec![1, 2],
            PathBuf::from("a"),
        );
        let moved = result;
        assert_eq!(StartUpgradeStatus::NotEnoughStorage, moved.status);
    }
}
