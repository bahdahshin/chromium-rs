// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/holding_space/holding_space_file.h` and `.cc`.

use std::path::PathBuf;

use url_s2::gurl::GURL;

/// `HoldingSpaceFile::FileSystemType`: the file system types of
/// `storage::FileSystemType`. The values are persisted to logs, so they must
/// not be renumbered or reused. Values 7 and 14 are not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileSystemType {
    Unknown = 0,
    Temporary = 1,
    Persistent = 2,
    Isolated = 3,
    External = 4,
    Test = 5,
    Local = 6,
    Dragged = 8,
    LocalMedia = 9,
    DeviceMedia = 10,
    Syncable = 11,
    SyncableForInternalSync = 12,
    LocalForPlatformApp = 13,
    Provided = 15,
    DeviceMediaAsFileStorage = 16,
    ArcContent = 17,
    ArcDocumentsProvider = 18,
    DriveFs = 19,
    SmbFs = 20,
    FuseBox = 21,
}

impl FileSystemType {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::Unknown;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FuseBox;
}

/// The file that backs a holding space item.
#[derive(Clone, Debug, PartialEq)]
pub struct HoldingSpaceFile {
    pub file_path: PathBuf,
    pub file_system_type: FileSystemType,
    pub file_system_url: GURL,
}

impl HoldingSpaceFile {
    pub fn new(
        file_path: PathBuf,
        file_system_type: FileSystemType,
        file_system_url: GURL,
    ) -> Self {
        Self {
            file_path,
            file_system_type,
            file_system_url,
        }
    }
}
