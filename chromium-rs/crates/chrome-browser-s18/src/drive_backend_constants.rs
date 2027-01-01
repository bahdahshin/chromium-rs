// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/drive_backend/drive_backend_constants.h`
//! and `drive_backend_constants.cc`.

/// `drive_backend::kSyncRootFolderTitle`.
pub const SYNC_ROOT_FOLDER_TITLE: &str = "Chrome Syncable FileSystem";

/// `drive_backend::kMimeTypeOctetStream`.
pub const MIME_TYPE_OCTET_STREAM: &str = "application/octet-stream";

/// `drive_backend::kDatabaseName`.
pub const DATABASE_NAME: &str = "DriveMetadata_v2";

/// `drive_backend::kDatabaseVersionKey`.
pub const DATABASE_VERSION_KEY: &str = "VERSION";

/// `drive_backend::kCurrentDatabaseVersion`.
pub const CURRENT_DATABASE_VERSION: i64 = 3;

/// `drive_backend::kDatabaseOnDiskVersion`.
pub const DATABASE_ON_DISK_VERSION: i64 = 4;

/// `drive_backend::kServiceMetadataKey`.
pub const SERVICE_METADATA_KEY: &str = "SERVICE";

/// `drive_backend::kFileMetadataKeyPrefix`.
pub const FILE_METADATA_KEY_PREFIX: &str = "FILE: ";

/// `drive_backend::kFileTrackerKeyPrefix`.
pub const FILE_TRACKER_KEY_PREFIX: &str = "TRACKER: ";

/// `drive_backend::kLastValidationTimeKey`.
pub const LAST_VALIDATION_TIME_KEY: &str = "LAST_VALID";

/// `drive_backend::kAppRootIDByAppIDKeyPrefix`.
pub const APP_ROOT_ID_BY_APP_ID_KEY_PREFIX: &str = "APP_ROOT: ";

/// `drive_backend::kActiveTrackerIDByFileIDKeyPrefix`.
pub const ACTIVE_TRACKER_ID_BY_FILE_ID_KEY_PREFIX: &str = "ACTIVE_FILE: ";

/// `drive_backend::kTrackerIDByFileIDKeyPrefix`.
pub const TRACKER_ID_BY_FILE_ID_KEY_PREFIX: &str = "TRACKER_FILE: ";

/// `drive_backend::kMultiTrackerByFileIDKeyPrefix`.
pub const MULTI_TRACKER_BY_FILE_ID_KEY_PREFIX: &str = "MULTI_FILE: ";

/// `drive_backend::kActiveTrackerIDByParentAndTitleKeyPrefix`.
pub const ACTIVE_TRACKER_ID_BY_PARENT_AND_TITLE_KEY_PREFIX: &str = "ACTIVE_PATH: ";

/// `drive_backend::kTrackerIDByParentAndTitleKeyPrefix`.
pub const TRACKER_ID_BY_PARENT_AND_TITLE_KEY_PREFIX: &str = "TRACKER_PATH: ";

/// `drive_backend::kMultiBackingParentAndTitleKeyPrefix`.
pub const MULTI_BACKING_PARENT_AND_TITLE_KEY_PREFIX: &str = "MULTI_PATH: ";

/// `drive_backend::kDirtyIDKeyPrefix`.
pub const DIRTY_ID_KEY_PREFIX: &str = "DIRTY: ";

/// `drive_backend::kDemotedDirtyIDKeyPrefix`.
pub const DEMOTED_DIRTY_ID_KEY_PREFIX: &str = "DEMOTED_DIRTY: ";

/// `drive_backend::kMaxRetry`.
pub const MAX_RETRY: i32 = 5;

/// `drive_backend::kListChangesRetryDelaySeconds`: one hour.
pub const LIST_CHANGES_RETRY_DELAY_SECONDS: i64 = 60 * 60;

/// `drive_backend::kInvalidTrackerID`.
pub const INVALID_TRACKER_ID: i64 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp() {
        assert_eq!(SYNC_ROOT_FOLDER_TITLE, "Chrome Syncable FileSystem");
        assert_eq!(MIME_TYPE_OCTET_STREAM, "application/octet-stream");
        assert_eq!(DATABASE_NAME, "DriveMetadata_v2");
        assert_eq!(DATABASE_VERSION_KEY, "VERSION");
        assert_eq!(CURRENT_DATABASE_VERSION, 3);
        assert_eq!(DATABASE_ON_DISK_VERSION, 4);
        assert_eq!(SERVICE_METADATA_KEY, "SERVICE");
        assert_eq!(FILE_METADATA_KEY_PREFIX, "FILE: ");
        assert_eq!(FILE_TRACKER_KEY_PREFIX, "TRACKER: ");
        assert_eq!(LAST_VALIDATION_TIME_KEY, "LAST_VALID");
        assert_eq!(APP_ROOT_ID_BY_APP_ID_KEY_PREFIX, "APP_ROOT: ");
        assert_eq!(ACTIVE_TRACKER_ID_BY_FILE_ID_KEY_PREFIX, "ACTIVE_FILE: ");
        assert_eq!(TRACKER_ID_BY_FILE_ID_KEY_PREFIX, "TRACKER_FILE: ");
        assert_eq!(MULTI_TRACKER_BY_FILE_ID_KEY_PREFIX, "MULTI_FILE: ");
        assert_eq!(
            ACTIVE_TRACKER_ID_BY_PARENT_AND_TITLE_KEY_PREFIX,
            "ACTIVE_PATH: "
        );
        assert_eq!(TRACKER_ID_BY_PARENT_AND_TITLE_KEY_PREFIX, "TRACKER_PATH: ");
        assert_eq!(MULTI_BACKING_PARENT_AND_TITLE_KEY_PREFIX, "MULTI_PATH: ");
        assert_eq!(DIRTY_ID_KEY_PREFIX, "DIRTY: ");
        assert_eq!(DEMOTED_DIRTY_ID_KEY_PREFIX, "DEMOTED_DIRTY: ");
        assert_eq!(MAX_RETRY, 5);
        assert_eq!(LIST_CHANGES_RETRY_DELAY_SECONDS, 3600);
        assert_eq!(INVALID_TRACKER_ID, 0);
    }
}
