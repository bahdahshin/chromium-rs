// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Error messages of the bookmarks extension API.
//!
//! Port of `chrome/browser/extensions/bookmarks/bookmarks_error_constants.{h,cc}`.

/// `kNoNodeError`.
pub const NO_NODE_ERROR: &str = "Can't find bookmark for id.";
/// `kNoParentError`.
pub const NO_PARENT_ERROR: &str = "Can't find parent bookmark for id.";
/// `kFolderNotEmptyError`.
pub const FOLDER_NOT_EMPTY_ERROR: &str = "Can't remove non-empty folder (use recursive to force).";
/// `kInvalidIdError`.
pub const INVALID_ID_ERROR: &str = "Bookmark id is invalid.";
/// `kInvalidIndexError`.
pub const INVALID_INDEX_ERROR: &str = "Index out of bounds.";
/// `kInvalidParentError`.
pub const INVALID_PARENT_ERROR: &str = "Parameter 'parentId' does not specify a folder.";
/// `kInvalidUrlError`.
pub const INVALID_URL_ERROR: &str = "Invalid URL.";
/// `kModifySpecialError`.
pub const MODIFY_SPECIAL_ERROR: &str = "Can't modify the root bookmark folders.";
/// `kEditBookmarksDisabled`.
pub const EDIT_BOOKMARKS_DISABLED: &str = "Bookmark editing is disabled.";
/// `kModifyManagedError`.
pub const MODIFY_MANAGED_ERROR: &str = "Can't modify managed bookmarks.";
/// `kCannotSetUrlOfFolderError`.
pub const CANNOT_SET_URL_OF_FOLDER_ERROR: &str = "Can't set URL of a bookmark folder.";
/// `kInvalidMoveDestinationError`.
pub const INVALID_MOVE_DESTINATION_ERROR: &str = "Can't move a folder to itself or its descendant.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_match_the_api_text() {
        assert_eq!(NO_NODE_ERROR, "Can't find bookmark for id.");
        assert_eq!(NO_PARENT_ERROR, "Can't find parent bookmark for id.");
        assert_eq!(
            FOLDER_NOT_EMPTY_ERROR,
            "Can't remove non-empty folder (use recursive to force)."
        );
        assert_eq!(INVALID_ID_ERROR, "Bookmark id is invalid.");
        assert_eq!(INVALID_INDEX_ERROR, "Index out of bounds.");
        assert_eq!(
            INVALID_PARENT_ERROR,
            "Parameter 'parentId' does not specify a folder."
        );
        assert_eq!(INVALID_URL_ERROR, "Invalid URL.");
        assert_eq!(
            MODIFY_SPECIAL_ERROR,
            "Can't modify the root bookmark folders."
        );
        assert_eq!(EDIT_BOOKMARKS_DISABLED, "Bookmark editing is disabled.");
        assert_eq!(MODIFY_MANAGED_ERROR, "Can't modify managed bookmarks.");
        assert_eq!(
            CANNOT_SET_URL_OF_FOLDER_ERROR,
            "Can't set URL of a bookmark folder."
        );
        assert_eq!(
            INVALID_MOVE_DESTINATION_ERROR,
            "Can't move a folder to itself or its descendant."
        );
    }
}
