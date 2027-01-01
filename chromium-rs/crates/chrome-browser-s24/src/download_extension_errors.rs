// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Error messages of the downloads extension API.
//!
//! Port of `chrome/browser/extensions/api/downloads/download_extension_errors.h`.

/// `kEmptyFile`.
pub const EMPTY_FILE: &str = "Filename not yet determined";
/// `kFileAlreadyDeleted`.
pub const FILE_ALREADY_DELETED: &str = "Download file already deleted";
/// `kFileNotRemoved`.
pub const FILE_NOT_REMOVED: &str = "Unable to remove file";
/// `kIconNotFound`.
pub const ICON_NOT_FOUND: &str = "Icon not found";
/// `kInvalidDangerType`.
pub const INVALID_DANGER_TYPE: &str = "Invalid danger type";
/// `kInvalidFilename`.
pub const INVALID_FILENAME: &str = "Invalid filename";
/// `kInvalidFilter`.
pub const INVALID_FILTER: &str = "Invalid query filter";
/// `kInvalidHeaderName`.
pub const INVALID_HEADER_NAME: &str = "Invalid request header name";
/// `kInvalidHeaderUnsafe`.
pub const INVALID_HEADER_UNSAFE: &str = "Unsafe request header name";
/// `kInvalidHeaderValue`.
pub const INVALID_HEADER_VALUE: &str = "Invalid request header value";
/// `kInvalidId`.
pub const INVALID_ID: &str = "Invalid downloadId";
/// `kInvalidOrderBy`.
pub const INVALID_ORDER_BY: &str = "Invalid orderBy field";
/// `kInvalidQueryLimit`.
pub const INVALID_QUERY_LIMIT: &str = "Invalid query limit";
/// `kInvalidState`.
pub const INVALID_STATE: &str = "Invalid state";
/// `kInvalidURL`.
pub const INVALID_URL: &str = "Invalid URL";
/// `kInvisibleContext`.
pub const INVISIBLE_CONTEXT: &str =
    "Javascript execution context is not visible (tab, window, popup bubble)";
/// `kNotComplete`.
pub const NOT_COMPLETE: &str = "Download must be complete";
/// `kNotDangerous`.
pub const NOT_DANGEROUS: &str = "Download must be dangerous";
/// `kNotInProgress`.
pub const NOT_IN_PROGRESS: &str = "Download must be in progress";
/// `kNotResumable`.
pub const NOT_RESUMABLE: &str = "DownloadItem.canResume must be true";
/// `kOpenPermission`.
pub const OPEN_PERMISSION: &str = "The \"downloads.open\" permission is required";
/// `kShelfDisabled`.
pub const SHELF_DISABLED: &str = "Another extension has disabled the shelf";
/// `kShelfPermission`.
pub const SHELF_PERMISSION: &str =
    "downloads.setShelfEnabled requires the \"downloads.shelf\" permission";
/// `kTooManyListeners`.
pub const TOO_MANY_LISTENERS: &str = "Each extension may have at most one onDeterminingFilename listener between all of its renderer execution contexts.";
/// `kUiDisabled`.
pub const UI_DISABLED: &str = "Another extension has disabled the download UI";
/// `kUiPermission`.
pub const UI_PERMISSION: &str = "downloads.setUiOptions requires the \"downloads.ui\" permission";
/// `kUnexpectedDeterminer`.
pub const UNEXPECTED_DETERMINER: &str = "Unexpected determineFilename call";
/// `kUserGesture`.
pub const USER_GESTURE: &str = "User gesture required";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_messages_are_joined_without_gaps() {
        assert_eq!(
            SHELF_PERMISSION,
            "downloads.setShelfEnabled requires the \"downloads.shelf\" permission"
        );
        assert_eq!(
            TOO_MANY_LISTENERS,
            "Each extension may have at most one onDeterminingFilename listener between all of its renderer execution contexts."
        );
    }
}
