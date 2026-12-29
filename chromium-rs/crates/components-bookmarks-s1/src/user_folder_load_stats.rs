// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/common/user_folder_load_stats.h`.

/// `bookmarks::UserFolderLoadStats`: stats about the user-generated bookmark
/// folders, recorded at profile load time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserFolderLoadStats {
    pub total_folders: i32,
    pub total_top_level_folders: i32,
    pub bookmark_bar_top_level_items: i32,
}
