// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/common/bookmark_constants.{h,cc}`.
//!
//! `base::FilePath::CharType` is `char` on Linux, so the file names are `&str`.

/// The actual file name is inconsistent with the variable name, for historical
/// reasons, and is kept to avoid risky migrations for existing users.
pub const LOCAL_OR_SYNCABLE_BOOKMARKS_FILE_NAME: &str = "Bookmarks";
pub const ACCOUNT_BOOKMARKS_FILE_NAME: &str = "AccountBookmarks";
pub const ENCRYPTED_LOCAL_OR_SYNCABLE_BOOKMARKS_FILE_NAME: &str = "EncryptedBookmarks2";
pub const ENCRYPTED_ACCOUNT_BOOKMARKS_FILE_NAME: &str = "EncryptedAccountBookmarks2";

/// There was a rollback at one point and these files were abandoned.
pub const OBSOLETE_ENCRYPTED_LOCAL_OR_SYNCABLE_BOOKMARKS_FILE_NAME: &str = "EncryptedBookmarks";
pub const OBSOLETE_ENCRYPTED_ACCOUNT_BOOKMARKS_FILE_NAME: &str = "EncryptedAccountBookmarks";

/// ID of the root node. This is also exposed externally through an extensions
/// API.
pub const ROOT_NODE_ID: i64 = 0;
